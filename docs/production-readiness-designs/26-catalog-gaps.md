# Catalog gaps: everyday apps, NVIDIA driver, self-update policy for AI tools, NO_COLOR

Findings covered: REC-21 (medium), REC-26 (medium), REC-32 (low), REC-36 (low)

Design only. Nothing here was built, installed or run. Upstream facts were read from the pinned upstream sources on 2026-12-07 (URLs below). The Alpine package facts come from the v3.24 `APKINDEX` of `main` and `community` on the same day.

## Problem

### REC-21: no PDF viewer, image viewer (LevitateOS), media player, office suite or mail client

- The default sets are in `distro/variants/levitate/distro.toml:203-209` and `distro/variants/acorn/distro.toml:180` (`[desktop] recipes`).
  - LevitateOS has Dolphin, Konsole, KWrite, Ark, Spectacle, KCalc, Skanlite and Firefox.
  - AcornOS has PCManFM-Qt, QTerminal, LXQt Archiver, LXImage-Qt, Mousepad, Qalculate, qps, Simple Scan and Firefox.
  - Neither OS has a PDF viewer, a media player, an office suite or a mail client. LevitateOS also has no image viewer.
- The default applications say the same thing.
  - `recipes/plasma.rhai:80-82` sends images and PDFs to Firefox.
  - `recipes/lxqt.rhai:68-70` sends PDFs to Firefox and images to LXImage-Qt.
  - `recipes/look.rhai:177-196` writes one desktop entry per MIME type. It has no kinds for video, audio, mail or office files.
- The catalog has none of these programs. `ls recipes/*.rhai` lists 73 recipes and no viewer, player, office or mail program.
- The plan names them: `docs/recipe-catalog.md:139-176`, layer 4.
  - `qpdfview`, `qview` and `mpv` are planned "from source". The source layers 2-3 are blocked (`docs/recipe-catalog.md`, "What blocks what"), so that route is far off.
  - The plan's `qpdfview` does not exist in Alpine v3.24. `okular`, `gwenview`, `haruna`, `mpv`, `papers`, `evince`, `thunderbird` and `libreoffice` all do (`community`).
- The cheap route already exists, and the catalog uses it for KCalc (`recipes/kcalc.rhai`), LXImage-Qt (`recipes/lximage-qt.rhai:20-44`) and Steam. That route is a "group" recipe: `PACKAGES` seeds per C library, and pins generated from the base and desktop locks by `cargo xtask base groups <distro>` (`xtask/src/tasks/groups.rs:1-45`).
- Office is decided: OnlyOffice, not LibreOffice (`docs/desktop-todo.md:508`, decision 13). OnlyOffice publishes only glibc builds, so it cannot run on AcornOS.

**How a group reaches a system, and a gap the audit did not name.**
- Every package group of an OS, of any `ABOUT.kind`, is copied into the release at `usr/lib/recipe/release-recipes/` (`distro/builder/src/update_release.rs:6-11`, `:96-121`, `:159-191`).
- `apply-release` reinstalls from the new release every group the root already holds (`tools/recipe/src/bin/recipe/release_route.rs:15-23`).
- On a root with a release, a catalog entry is refused when the release carries its name, or when `is_system_group` is true (`tools/recipe/src/sources.rs:122-143`). `is_system_group` is true only for `ABOUT.kind == "system"`, or `library` with a `system` output.
- So a new `kind: "app"` group, such as a future `okular.rhai`, is **not** refused when it comes from the public catalog. A 1.0 machine whose release does not carry it would install it with pins taken from a newer lock than its own `desktop-libs` and `plasma`. The program can then fail at start with missing symbols.
- **Correction to topic 07** (`07-recipe-catalog-trust.md:19`): the release refuses catalog copies of its own recipes and of `kind: "system"` groups. It does not refuse every system-output group.

### REC-26: no NVIDIA proprietary driver

- `recipes/steam.rhai:64` says: "For NVIDIA's proprietary driver, install its recipe, which must bring its 32-bit libraries too; that recipe is still to be written." A user can act on neither half.
- `recipes/graphics-drivers.rhai:40-41` installs Mesa only. On NVIDIA hardware that means nouveau. LevitateOS's `mesa-vulkan-drivers` includes NVK. AcornOS installs only the Intel and AMD Vulkan drivers.
- The base ships NVIDIA's GPU firmware for nouveau (`distro/variants/levitate/distro.toml:181`). The kernel has `CONFIG_DRM_NOUVEAU=m` and `CONFIG_MODVERSIONS=y` (`distro/variants/_shared/kconfig:458`, `:105`).
- The owner left NVIDIA for later on 2026-11-16 (`docs/desktop-todo.md:481-493`). That note lists five blockers, and all five still hold:
  1. Kernel publishing ships no build tree.
  2. A catalog recipe cannot read the target kernel.
  3. A module installed by a recipe is left behind by a release with a new kernel.
  4. No `depmod` runs after a system change. `distro/builder/os-recipes/root-effects.rhai:1-33` rebuilds caches but not the module index. `modules.dep` comes with the kernel bundle (`distro/builder/src/release.rs:314-316`). The builder only copies the effects recipe into the base as text (`distro/builder/src/pipeline/source.rs:238-254`). It never runs it on the system image, so the live ISO and a freshly extracted root have only the bundle's `modules.dep`.
  5. NVIDIA's driver did not compile on kernel 7.3. LevitateOS pins 7.3.4 (`distro/builder/os-recipes/kernel/metadata.rhai`).
- Two more facts bear on the design:
  - Kernel modules are signed at build, and topic 19 deletes the signing key after upload (`19-kernel-and-mac-hardening.md`, item 4, D7). Topic 19 also proposes turning on `sig_enforce`. After that, an unsigned NVIDIA module needs a boot-entry change to load.
  - AcornOS is musl. NVIDIA's user-space driver is glibc-only. Under the owner's rule (never force glibc-only programs onto AcornOS), AcornOS gets no proprietary NVIDIA driver.
  - Recipe refuses setuid and setgid files in a package (`tools/recipe/src/packages.rs:636-657`). NVIDIA's `nvidia-modprobe` is normally setuid root, so a Recipe group cannot ship it that way.
  - The installed initramfs loads no DRM driver. Its module list is storage, USB and filesystems only (`tools/recinit/src/modules.rs:50-83`). Nouveau therefore loads from the root, after the root's `modprobe.d` is read.
- `docs/release-readiness.md:37` lists the NVIDIA driver as a known limit for the first release. The release notes and website do not state it in a place a Steam user would see.

### REC-32: colour when piped, `NO_COLOR` ignored

- `recipe hash` styles its stdout with `owo-colors` whatever stdout is (`tools/recipe/src/bin/recipe/commands.rs:801-823`).
- **Correction to the audit ("only `recipe hash`").** Narration is coloured too. All diagnostics go to stderr through `diagnostics::write` (`tools/recipe/src/diagnostics.rs:43-48`), and `core/output/narration.rs:7-48` styles every action, step, success, warning and error line with no terminal check. `owo-colors = "4"` has no `supports-colors` feature (`tools/recipe/Cargo.toml:54`), so the styling is unconditional.
  - In a worker, the coloured lines travel to the coordinator and into `worker.log`.
  - The GUI has to strip the escape codes itself: `tools/gui/kit/run.cpp:97` and `tools/gui/recipe/src/client.cpp:400`.
- `list`, `show` and `info` style stdout only on a terminal. They print JSON otherwise (`commands.rs:191`, `:2140-2160`, `:2291-2315`). Those paths are fine.
- Nothing in `tools/recipe/src` reads `NO_COLOR`.
- `recab`, `recupdate` and the Qt apps emit no colour. Ginux's CLI does (`tools/ginux/crates/ginux-cli/src/lib.rs`). Ginux is upstream's code and is out of scope here.

### REC-36: self-update of the AI tools

`claude-code.rhai:61-74` is the model to follow. `bin/claude` is a launcher. It exports the two documented switches and execs `lib/claude-code/claude`.

The other four recipes ask the user to set a switch. What the pinned versions really do:

| Recipe | What the pinned version does | Recipe text today |
|---|---|---|
| `codex` 0.167.2 (`codex.rhai:17`) | Checks GitHub at start-up and shows a notice. It installs only through npm, bun, pnpm, brew or its own standalone folder `~/.codex/packages/standalone` (`codex-rs/tui/src/update_action.rs:13-40`, `install-context/src/lib.rs:20-58`). A copy in a Recipe package matches none of them, so it never replaces itself. The switch is `check_for_update_on_startup` (`codex-rs/tui/src/updates.rs:27-28`). | asks the user to edit `~/.codex/config.toml` |
| `opencode` 1.19.5 (`opencode.rhai:20`) | "Checking never installs anything. Updates only happen when the user runs `/update` or `opencode upgrade`" (`packages/opencode/src/cli/upgrade.ts:7`). The switches are config `autoupdate: false` and env `OPENCODE_DISABLE_AUTOUPDATE` (`upgrade.ts:23`, `packages/core/src/flag/flag.ts:23`). | names a config key, `"update": "disable"`, that does not exist |
| `pi` 1.5.2 (`pi.rhai:21`, launcher `:50-61`) | A bun binary. Self-update is "unavailable" for it, and `pi update` prints "Download from: https://github.com/earendil-works/pi/releases/latest" (`packages/coding-agent/src/config.ts:121-131`, `:363-371`). The start-up check honours `PI_SKIP_VERSION_CHECK` (`utils/version-check.ts:98`). `PI_SELF_UPDATE_COMMAND` replaces the self-update command (`config.ts:338-344`). | asks the user to export `PI_SKIP_VERSION_CHECK=1` |
| `muse` 1.4.18 (`muse.rhai:19`, `:43-45`) | The recipe installs Meta's bare binary as `bin/muse`. `MUSE_NO_AUTO_UPDATE` is read by Meta's shell launcher (`update_binary`, around line 1091 of that script), which the recipe does not install. Whether the binary updates itself is not known. | asks the user to export a variable the installed file may not read |

**Correction to the audit.** At the pinned versions, codex, opencode and pi cannot replace the files Recipe installed. The real problems are:

- start-up network checks;
- notices and commands that send the user to npm, GitHub or a curl installer instead of `recipe update`;
- `opencode upgrade`, which installs a second copy elsewhere;
- recipe text that names a wrong key (opencode) or a switch the installed file may ignore (muse).

Muse is unverified either way. A user-scope package is owned by the user. A tool that did rewrite itself would leave files that no longer match the receipt. Severity low stands.

## Constraints and prior decisions

- Recipe is the package manager. No Flatpak or app store, and no Snap or AppImage route for OnlyOffice.
- No feature calls a model. The AI-tool launchers only set the program's own switches.
- AcornOS stays small, strict and musl. No glibc-only program is forced onto it: no OnlyOffice, no NVIDIA user space, no Steam.
- System groups change only with a release (`docs/release-engineering.md` §8 item 7, kept by topic 03). New groups therefore reach machines through a release.
- No compatibility layers. LevitateOS 1.0 and AcornOS 1.0 are installed, run the 1.0 Recipe, and update through `recab update` / `recupdate` (topics 02, 03, 15).
- Text gives facts and the way forward. Every refusal names its override.
- CI runs quick checks only. Groups, VMs and hardware run locally.
- Office: OnlyOffice, not LibreOffice (decision 13). NVIDIA: "supported as a Recipe recipe (the proprietary module built per kernel); nouveau stays the default" (decision 5).
- Topic 19 owns module signing and `sig_enforce`. Topic 12 owns Secure Boot and MOK. Topic 05 owns durable downloads, which matters because the Alpine pins rot. Topic 04 owns source offers, which matter because shipping the NVIDIA open module makes us a GPL distributor.

## Options considered

**Everyday apps**

1. *Build them from source* (the layer-4 plan): `qpdfview`, `qview`, `mpv`. Rejected for now. It needs layers 2-3 (`gxx`, Qt from source), which are blocked. `qpdfview` is not even packaged in Alpine.
2. *Upstream binaries carried as packages* (the Antigravity pattern) for everything. Rejected except for OnlyOffice. Each program would carry its own runtime of hundreds of MB, and AcornOS could run none of them.
3. *Groups from the distribution's own packages* (the KCalc / LXImage-Qt / Steam pattern). **Chosen.** The machinery, the pin generator and the release delivery already exist, and the builds are the same ones the rest of the desktop uses.
4. *Ship the new groups in the public catalog for every release.* Rejected. A 1.0 machine would install pins made for another lock (see Problem). The catalog index stops listing package groups instead (D4).

**NVIDIA**

1. *State it plainly and write nothing more.* This is the interim. It is not enough for a daily-driver OS with Steam in the catalog.
2. *Build the module on the user's machine* (DKMS-like): a recipe compiles NVIDIA's module against a kernel build tree. Rejected for these reasons:
   - kernel publishing would have to ship a pinned build tree;
   - every user would compile;
   - the module would be unsigned, so it breaks under topic 19's `sig_enforce` and under Secure Boot lockdown;
   - the "left behind on a kernel change" problem stays.
3. *Ship the open module in the base, inside the kernel bundle.* Rejected. With `nvidia.ko` indexed in every root, udev loads it by modalias on every NVIDIA machine, without the user space or GSP firmware it needs, and it competes with nouveau.
4. *Build and sign NVIDIA's open kernel module in `kernel publish`, next to the kernel, and ship it in a release-carried group with NVIDIA's user space fetched on the user's machine.* **Chosen.** The module is signed by the same throw-away key as the in-tree modules, it changes with the kernel, `apply-release` brings the matching one, and NVIDIA's proprietary files are never redistributed.
5. *Proprietary closed modules, for GPUs older than Turing.* Rejected. NVIDIA's open modules support Turing (GTX 16, RTX 20) and newer only. Older GPUs need the closed module, which we could not legally sign and ship. Those GPUs stay on nouveau (D7).

**NO_COLOR**

1. *Strip escape codes in `diagnostics::write`.* Rejected. It leaves `println!` paths (`hash`), and the worker cannot know the coordinator's terminal.
2. *`owo-colors` `supports-colors` feature with `set_override`.* Rejected. The override affects only `if_supports_color` calls, so every call site changes anyway.
3. **Chosen:** one process-wide colour decision, made once, and a small style helper that every call site uses. The worker never colours.

**Self-update**

1. *Leave it to the user* (today). Rejected. It is the finding.
2. *Write the tools' config files.* Rejected. Recipes do not write into the home folder (`claude-code.rhai:12-13`).
3. *A Recipe format field that generates launchers.* Rejected. It is a format change for five recipes.
4. *A shared Rhai module `launcher.rhai`.* Rejected. Today only release groups import a module (`konsole`, `firefox`, `lxqt`, `plasma`, `pcmanfm-qt`, `qterminal`), so the 1.0 Recipe has never fetched a catalog package that imports one. The launcher is five lines.
5. **Chosen:** a launcher written inline in each recipe, as `claude-code.rhai:61-74` does, setting the program's documented switch.

**NVIDIA module loading**

1. *`depmod` in root effects, with `modules.*` moved out of the base* (the first draft). Rejected. The builder never runs root effects on the image (`pipeline/source.rs:238-254`), so the live ISO and a fresh root would lose their index. A failed effects run on a release with a new kernel leaves that kernel with no index. And `root-effects.rhai` is shared, so AcornOS boot would carry the risk too.
2. *A load service that runs `insmod` at boot.* Rejected. Autoload by PCI ID is lost.
3. **Chosen:** `modprobe.d` lines shipped by the group. An `alias` line maps NVIDIA's display-class PCI IDs to `nvidia-drm`. `install` lines load the modules from their own folder with `insmod`. kmod reads aliases and install commands from its configuration without `modules.dep`, and udev's module loading runs the install commands. Nothing changes in the base, in the kernel bundle or in root effects, and AcornOS is untouched.

## Design

### A. Everyday apps (REC-21)

**A1. The apps.**

| Need | LevitateOS (Plasma, Fedora 45) | AcornOS (LXQt, Alpine 3.24) | Form |
|---|---|---|---|
| PDF viewer | `okular` | `papers` (GTK 4 + libadwaita; Simple Scan already brings both) (D2) | group |
| Image viewer | `gwenview` | LXImage-Qt (exists) | group |
| Media player | `haruna` (KDE, libmpv) | `mpv` | group |
| Mail | `thunderbird` | `thunderbird` | group |
| Office | `onlyoffice` (upstream RPM, glibc) | none in this design; LibreOffice optional (D3) | package (L) / group (A) |

- Each group recipe is written like `lximage-qt.rhai`: `kind: "app"`, a `system` output, `PACKAGES` per libc, and `deps = ["desktop-libs"]` plus `plasma` or `lxqt` where its KDE or LXQt libraries live.
- `cargo xtask base lock <distro>` adds the seeds to the desktop lock. `cargo xtask base groups <distro>` writes the pins.
- `ABOUT.details` follows the house style. It says, for example, that Haruna on LevitateOS plays H.264 and AAC only with the `codecs` recipe, and that Alpine's mpv plays them as shipped.
- **OnlyOffice** is a user-scope package recipe in the Antigravity pattern (`recipes/antigravity.rhai`):
  - upstream's versioned `onlyoffice-desktopeditors.x86_64.rpm` from `github.com/ONLYOFFICE/DesktopEditors/releases`, pinned by SHA-256;
  - files under `lib/onlyoffice/`, with a launcher in `bin/`;
  - the desktop runtime carried (`desktop-runtime`);
  - `libc: ["glibc"]`, `systems: ["levitateos"]`, licence AGPL-3.0.
  - The implementer confirms that the Linux build has no self-updater. If it has one, the launcher turns it off as in C.

**A2. Default or optional (D1).** The recommendation:

- The PDF viewer, image viewer and media player join `[desktop] recipes` and the `desktop` category in both `distro.toml` files. They are small, and the desktop already opens those files badly.
- Mail and office stay optional, installed from the Recipe app or with `sudo recipe install thunderbird`.

**A3. Default applications.**
- `look::mimeapps(apps)` (`recipes/look.rhai:177-196`) takes a list per kind and writes them in order. The XDG rule is that the first installed entry wins, so an absent viewer falls back to Firefox with no extra code:
  ```
  application/pdf=org.kde.okular.desktop;org.mozilla.firefox.desktop;
  ```
- New kinds:
  - `video`: `video/mp4`, `video/webm`, `video/x-matroska`, `video/quicktime`;
  - `audio`: `audio/mpeg`, `audio/ogg`, `audio/flac`, `audio/x-wav`, `audio/mp4`;
  - `mail`: `x-scheme-handler/mailto`, `message/rfc822`;
  - `office`: the OpenDocument and OOXML types.
- `plasma.rhai:80-82` and `lxqt.rhai:68-70` list the viewer first and Firefox second. Thunderbird and OnlyOffice are listed for their kinds even when they are optional. An entry that is not installed is skipped.

**A4. Package groups come only with a release (D4).** Two changes in Recipe, both needed:

1. `recipe index` (`tools/recipe/src/catalog.rs:180-260`) leaves out every recipe that has a `system` output and a `NAME.pins` file (a "package group"), with one line on stderr per group left out.
   - This also protects 1.0 machines, because their Recipe never sees the entry. The 1.0 Recipe cannot be changed.
   - Groups reach machines only through `usr/lib/recipe/release-recipes/`, or through a folder source a person adds.
   - The recipes repo's README says so.
2. `sources::release_refusal` (`sources.rs:132-143`) refuses any remote entry that is a package group, not only `kind: "system"`. This covers older indexes still cached on a machine. The text:
   > okular comes with system releases, not from a catalog. This system runs LevitateOS 1.0, whose release does not include it. Update the system (`sudo recab update`), then install it. A recipe folder of your own (`recipe source add --path FOLDER`) can hold your own recipe for it.

   The folder source is the override.

**Order of rollout.** The window this closes is open on 1.0 machines today, and the `release_refusal` change cannot reach them (their Recipe is fixed). So the order is strict:
1. The index rule (change 1) lands in Recipe, and the recipes repo's quick CI runs `recipe index --check`, which fails when a package group is listed.
2. The published index is regenerated with that Recipe and checked to list no package group.
3. Only then is the first new group recipe (`okular.rhai` or any other in A1, or `nvidia-driver.rhai`) committed to `recipes/`.

The CI check of step 1 is what holds the order: a group recipe committed early makes the recipes repo's CI fail.

The installer already installs the default set from the release's own recipes. recsetup's software step installs the list in `/usr/lib/recsetup/default-set` with its `recipes/` folder (`tools/recstrap/src/lib.rs:23-29`), and the builder fills that folder from the same `recipes/` commit the release is built from (`distro/builder/src/default_set.rs:1-20`). No switch is needed. `apply-release` later finds those packages by name in the release's recipes (`release_route.rs:15-23`).

**A5. Thunderbird security.** Thunderbird has Firefox's CVE cadence. Its pins change only with a release, so it joins Firefox in topic 03's watch list and release triggers. No second channel.

### B. NVIDIA (REC-26)

**B0. Now: state it plainly (next release, S).** `steam.rhai:64` replaces its NVIDIA sentence with:

> Graphics: the system's drivers are Mesa's: AMD and Intel, and NVIDIA through nouveau and the NVK Vulkan driver. NVK runs many games on NVIDIA GPUs from the GTX 16 and RTX 20 series on; older NVIDIA GPUs are slow with nouveau. NVIDIA's own driver is not available yet (LevitateOS) and cannot run on AcornOS.

The same fact goes into:
- the release notes' known limits;
- the website's requirements table (topic for LEV-16);
- `graphics-drivers.rhai`'s details.

When B1-B6 ship, the sentence changes to name `nvidia-driver`.

**B1. Where the module is built.**
- `cargo xtask kernel publish levitate` (`xtask/src/tasks/kernels/publish.rs`) gets a step `nvidia` between `build` and `package`. It builds NVIDIA's open kernel modules (`github.com/NVIDIA/open-gpu-kernel-modules`, tag = driver version, tarball pinned by SHA-256) against the just-built tree, with `make modules SYSSRC=…`.
- It signs each `.ko` with `scripts/sign-file` and the build's own key, before topic 19's step deletes that key.
- It packages the modules as a separate prebuilt, family `nvidia-kmod`, key `<kernel.release>-<driver version>`. They are not in the kernel bundle, so they are not indexed in every root.
- The driver version and the two SHA-256s are one table in `distro/builder/os-recipes/kernel/metadata.rhai`, next to the kernel pin: `nvidia: #{ version, open_sha256, run_sha256 }`. A kernel bump and a driver bump are edited in one place.
- If the module does not build, the step fails and names the compiler error. `--without nvidia` is the override. It publishes the kernel with no `nvidia-kmod`, and B5 then applies.

**B1a. Pinning the group to the module (the generator).** A release recipe may be compiled only from files in `recipes/` (`distro/builder/src/update_release.rs:135-154`), and release recipes are copied as they are (`:159-191`). So `nvidia-driver.rhai` cannot import `metadata.rhai`. A generated file carries the pins instead:
- `cargo xtask kernel nvidia-pins levitate` writes `recipes/nvidia-facts.rhai`, a generated module like `recipes/os-facts.rhai` ("written by `cargo xtask kernel nvidia-pins`; do not edit"). It holds:
  - `available` (true or false);
  - the kernel release;
  - the `nvidia-kmod` prebuilt's key, URL and SHA-256;
  - the driver version and the `.run` SHA-256, from `metadata.rhai`.
- It reads `metadata.rhai` and the published prebuilt's release asset. `kernel publish levitate` runs it as its last step, so a publish always leaves matching pins.
- After `kernel publish levitate --without nvidia`, it writes `available: false`. That is the "unavailable" form of B5. There is one recipe file, and it reads `available`.
- `--check` writes nothing. It fails when the file differs from what a run would write, or when its kernel release differs from the release `metadata.rhai` pins for LevitateOS. The local release run (`cargo xtask base groups levitate --check`) runs it too. The override is to run `kernel nvidia-pins levitate --unavailable`, which writes the unavailable form on purpose.
- `nvidia-facts.rhai` is a module in `recipes/`, so `recipe_files` copies it into the release with the group (`update_release.rs:133-154`). Release groups import modules today (`plasma`, `lxqt`), so this is a tried path for a release group.

**B2. The group `recipes/nvidia-driver.rhai`.**
- `kind: "system"`, `category: "drivers-codecs"`, `libc: ["glibc"]`, `systems: ["levitateos"]`, a `system` output, `deps = ["graphics-drivers", "lib32"]`.
- Sources:
  - the `nvidia-kmod` prebuilt, pinned by `recipes/nvidia-facts.rhai` (B1a);
  - NVIDIA's `NVIDIA-Linux-x86_64-<ver>.run` from `download.nvidia.com`, pinned by SHA-256 from the same file. It is fetched on the user's machine and never mirrored or redistributed, like Steam's tarball.
- The recipe runs in its Ginux domain. It extracts the `.run` with `--extract-only` (a makeself archive) and places, as NVIDIA's `.manifest` in the archive lists:
  - the GLX, EGL, GBM and Vulkan libraries and their vendor JSON files;
  - `nvidia-smi` and `nvidia-modprobe`, both mode 0755. Recipe refuses setuid files (`packages.rs:636-657`), and none is needed: the udev rule below runs `nvidia-modprobe` as root;
  - the GSP firmware, to `usr/lib/firmware/nvidia/<ver>/`;
  - the 32-bit libraries under `usr/lib/` for Steam.
- It adds:
  - the modules to `usr/lib/nvidia-kmod/<kernel.release>/`. They stay out of `usr/lib/modules/`, so the kernel's module tree stays exactly the base's (its digest is in the release manifest, `distro/builder/src/release_manifest.rs:84-123`);
  - `usr/lib/modprobe.d/nvidia.conf` (B3);
  - `usr/lib/udev/rules.d/70-nvidia.rules`: when the `nvidia` module appears, run `nvidia-modprobe -c0 -u` to make `/dev/nvidia*`. udev runs it as root.
- It does not install `nvidia-settings` (GTK, optional), the CUDA libraries or the installer.
- `ABOUT.details` covers:
  - supported GPUs: Turing and newer;
  - NVIDIA's licence: proprietary user space, MIT/GPL-2.0 module;
  - the fact that it replaces nouveau;
  - how to go back: `sudo recipe remove nvidia-driver`, then reboot. Nouveau returns.
- Release-carried: `update_release::group_recipes` already picks it up. The public index leaves it out (A4).

**B3. Loading the modules, with no `depmod`.** The base keeps its `modules.*` files from the kernel bundle, as today (`release.rs:308-316`). Root effects do not change. The group ships `usr/lib/modprobe.d/nvidia.conf` and one small script.
- `usr/libexec/nvidia-kmod-load` (sh). It loads, in order and skipping any already in `/proc/modules`:
  1. `modprobe drm_kms_helper` (in-tree, found through the base's `modules.dep`);
  2. `insmod /usr/lib/nvidia-kmod/$(uname -r)/nvidia.ko`;
  3. `nvidia-modeset.ko`;
  4. `nvidia-drm.ko modeset=1 fbdev=1`;
  5. `nvidia-uvm.ko`.
  If the folder for the running kernel is missing, it prints "NVIDIA's module for kernel X is not installed; run `sudo recipe install nvidia-driver`" and exits 1.
- `nvidia.conf`:
  - `blacklist nouveau`;
  - `alias pci:v000010DEd*sv*sd*bc03sc*i* nvidia-drm` (every NVIDIA display-class device);
  - `install nvidia /usr/libexec/nvidia-kmod-load`, and the same line for `nvidia-modeset`, `nvidia-drm` and `nvidia-uvm`. `insmod` takes no options from `modprobe.d`, so the options sit in the script.
- How it loads. udev's module loading reads the device's modalias, resolves it through the `alias` line (kmod matches configuration aliases by pattern, without `modules.dep`) and runs the `install` command. `modprobe nvidia-drm` by hand does the same.
- The blacklist works because the initramfs loads no DRM driver (`tools/recinit/src/modules.rs:50-83`). Nouveau would load only from the root, where the blacklist is read first. The scenario checks it.
- `sudo recipe remove nvidia-driver` removes the files. The next boot loads nouveau again, by the base's own index.
- AcornOS is untouched: no shared recipe or base file changes. Its busybox `modprobe` (`release.rs:304-306`) never sees this file, because AcornOS gets no NVIDIA group.

**B4. Signing and Secure Boot.**
- The kernel's build key signs the module, and that key is in the kernel's built-in keyring. The module therefore loads with topic 19's `sig_enforce` on and with topic 12's lockdown `integrity` under Secure Boot.
- No MOK step and no `module.sig_enforce=0` are needed. Topic 19's text for unsigned modules stays for users' own modules.

**B5. Kernel changes.**
- A release with a new kernel carries `nvidia-facts.rhai` pinned to that kernel's `nvidia-kmod` (B1a). `apply-release` step 3 reinstalls `nvidia-driver` into the new root (`release_route.rs:15-18`). The modules sit in a folder named by kernel release, and the load script picks the running kernel's folder, so the old module never meets the new kernel.
- If `kernel publish` ran with `--without nvidia`, `nvidia-facts.rhai` says `available: false` and `nvidia-driver.rhai` installs its "unavailable" form:
  - no sources;
  - its `system` output holds only `usr/share/doc/nvidia-driver/README`;
  - its details say: "NVIDIA's driver <ver> does not build for kernel <release> yet. This release installs no NVIDIA driver; nouveau runs the screen. A later release brings it back."
- `apply-release` installs that form over the old one. The blacklist goes away, and the machine boots on nouveau rather than without a driver.
- The release notes say so. `recab update` and recupdate show the release notes (topic 03).

**B6. AcornOS.** No recipe. AcornOS's `graphics-drivers` gains NVK (`mesa-vulkan-nouveau`, if Alpine 3.24 names it so; the implementer checks) so NVIDIA GPUs get Vulkan. The AcornOS details state the fact.

### C. AI tools (REC-36)

**C1. An inline launcher per recipe.** Each recipe carries its own `LAUNCHER` constant and a `build` that writes it, exactly as `claude-code.rhai:61-74` does. The script resolves `readlink -f "$0"`, exports the program's switches and runs `exec "$tool_root/lib/<target>" <args> "$@"`. Values are fixed strings in the recipe and are quoted with single quotes. No shared module: no catalog package imports one today, so the 1.0 Recipe has never fetched one, and five lines per recipe cost less than that risk.

**C2. Per tool.**

| Recipe | Files | Launcher sets | `ABOUT.details` says |
|---|---|---|---|
| `claude-code` | unchanged | `DISABLE_AUTOUPDATER=1`, `DISABLE_UPDATES=1` | unchanged |
| `codex` | `lib/codex/codex` | arg `-c check_for_update_on_startup=false` | "The codex command here turns off codex's update check; Recipe updates it (`recipe update codex`)." |
| `opencode` | `lib/opencode/opencode` | `OPENCODE_DISABLE_AUTOUPDATE=1` | the same; drops the wrong `"update": "disable"` sentence; says `opencode upgrade` would install a second copy outside Recipe |
| `pi` | `lib/pi/` (as now) | `PI_PACKAGE_DIR` (as now), `PI_SKIP_VERSION_CHECK=1`, `PI_SELF_UPDATE_COMMAND='recipe update pi'` (D10) | `pi update` runs `recipe update pi` |
| `muse` | `lib/muse/muse` | `MUSE_NO_AUTO_UPDATE=1` (harmless if the binary ignores it) | what is known: Meta's launcher is not installed; whether the binary checks for updates is stated after the scenario in Verification has run |

- Codex's `-c` is a top-level option that applies to every subcommand. The implementer confirms that `codex -c k=v exec …`, `codex -c k=v mcp …` and `codex -c k=v --version` work at 0.167.2. If one of them does not, the launcher places `-c` after the subcommand for that case, or leaves the check on and the details text says so. It never writes `~/.codex`.
- Each recipe's `steps.build` says "Writes the launcher bin/<cmd>, which turns the program's own update check off; nothing is compiled."

**C3. The rule, written down.** `tools/recipe/WRITING_RECIPES.md` gets a short section:

> A program that checks for or installs its own updates gets a launcher, written in the recipe as `claude-code.rhai` writes its own, that turns that off with the program's documented switch. The recipe names where the switch is documented. Recipe is the only way the program changes. A recipe never writes the user's configuration for this.

`antigravity.rhai:12` (Electron updater) is the same class. Removing `resources/app-update.yml` is tried there in its own change, once someone has checked that the app tolerates its absence. That is listed, not designed, here.

### D. Colour (REC-32)

- New module `tools/recipe/src/core/output/style.rs`:
  - `pub fn decide(stdout_tty, stderr_tty)` is called once in `main` before any output. Colour is on for a stream only when that stream is a terminal, `NO_COLOR` is unset or empty, and `TERM` is not `dumb`. Two `AtomicBool`s hold the result.
  - `pub fn paint(stream, text, Style) -> Cow<str>` returns the plain text when colour is off for that stream. `Style` is `Bold`, `Dim`, `Cyan`, `Green`, `Yellow` or `Red`.
- `narration.rs` paints for `Stream::Err`. `commands.rs` paints for `Stream::Out` (`hash`, `list`, `show`, `source list`). No other `owo_colors` use remains.
- The worker never colours. Its diagnostics travel as records on its stdout to the coordinator, never to a terminal (`tools/recipe/src/diagnostics.rs:1-14`), so the worker's `decide` is fixed to off. The coordinator-worker protocol (`WorkerRequest`, `worker/records.rs:131`) does not change. The coordinator relays the worker's lines as plain text and colours only its own narration. `worker.log` never holds Recipe's escape codes. The cost: a recipe's own step lines are plain even on a terminal. The GUI never runs Recipe on a terminal, so its stripping code becomes dead. It stays harmless and is removed in the next GUI change.
- Programs a recipe runs (compilers, `make`) may still print their own colour into `worker.log`. That is their output, not Recipe's, and is out of scope here.
- No `--color` flag and no `FORCE_COLOR` (D11). Indicatif progress already hides itself off a terminal, and this design does not touch it.

## Changes by component

| Component | Change |
|---|---|
| `recipes/okular.rhai`, `gwenview.rhai`, `haruna.rhai` (L), `papers.rhai`, `mpv.rhai` (A), `thunderbird.rhai` (both) | new group recipes; pins from `base lock` + `base groups` |
| `recipes/onlyoffice.rhai` | new package recipe (LevitateOS), carrying `desktop-runtime` |
| `recipes/libreoffice.rhai` (A) | only if D3 says yes |
| `recipes/look.rhai` | `mimeapps` takes lists; new kinds video, audio, mail, office |
| `recipes/plasma.rhai`, `recipes/lxqt.rhai` | `apps` lists, viewer first and Firefox second |
| `distro/variants/{levitate,acorn}/distro.toml` | defaults per D1 in `[desktop] recipes` and the `desktop` category |
| `tools/recipe/src/catalog.rs` | `index()` leaves out package groups |
| `tools/recipe/src/sources.rs` | `release_refusal` refuses every remote package group; new text |
| `recipes/README.md`, `docs/recipe-catalog.md` §4-5 | groups come with releases; layer-4 table updated |
| `recipes/steam.rhai:64`, `recipes/graphics-drivers.rhai` details | B0 text |
| `xtask/src/tasks/kernels/publish.rs` | step `nvidia`, `--without nvidia`, prebuilt family `nvidia-kmod` |
| `distro/builder/os-recipes/kernel/metadata.rhai` | `nvidia` pin table |
| `xtask` (new `kernel nvidia-pins`, with `--check` and `--unavailable`) | writes `recipes/nvidia-facts.rhai` (B1a); `kernel publish levitate` runs it last |
| `recipes/nvidia-facts.rhai` | generated module: pins, or `available: false` |
| `recipes/nvidia-driver.rhai` | new release group (B2), with its "unavailable" form (B5); ships `nvidia.conf`, `nvidia-kmod-load`, `70-nvidia.rules` (B3) |
| `distro/builder/src/source_offer.rs` (topic 04) | `SOURCES.txt` names the NVIDIA open module source |
| AcornOS `recipes/graphics-drivers.rhai` | add NVK |
| `recipes/{claude-code,codex,opencode,pi,muse}.rhai` | inline launchers and corrected details |
| `tools/recipe/WRITING_RECIPES.md` | the self-update rule |
| `tools/recipe/src/core/output/style.rs` (new), `narration.rs`, `bin/recipe/commands.rs`, `bin/recipe/*` main, worker entry (colour fixed off) | colour decision |
| release notes, website requirements | NVIDIA and office facts per OS |

## Installed 1.0 systems

- **New groups (REC-21, REC-26):** they arrive with the next release of each OS (LevitateOS 1.x, AcornOS's next serial), through `recab update` on A/B and topic 15's path on mutable systems.
  - `apply-release` installs only the groups a root already holds, so an updated machine does not get the new defaults by itself. The release notes give the command (`sudo recipe install okular gwenview haruna`), and the Recipe app lists them from the release source.
  - Until then, a 1.0 machine never sees these groups: the public index no longer lists them (A4), and the 1.0 Recipe reads only the index.
  - Fresh installs from the new ISO get the defaults.
- **OnlyOffice:** a catalog package. A 1.0 machine installs it right away with the 1.0 Recipe (`recipe install onlyoffice`, user scope, no root), once its `desktop-runtime` dependency is in the catalog.
- **NVIDIA:** the B0 text reaches 1.0 machines with the next release's `steam` group and immediately through the website. The driver needs the release that carries `nvidia-driver`.
- **AI-tool launchers (REC-36):** catalog recipes. A changed recipe file is "an update" (`recipe updates` help, `tools/recipe/src/bin/recipe/cli.rs:241`), so `recipe update codex` (or the GUI's Update) installs the launcher on a 1.0 machine with no OS update.
- **Colour (REC-32) and the `release_refusal` change (A4.2):** the Recipe binary is a base file. It is a `Rootfs` live tool (`distro/builder/src/pipeline/live_tools.rs:49`), so it is in `base.tar.zst`, and `apply-release` writes it. The next OS release brings it. Standalone hosts get it with the next Recipe release (topic 08).
- **recab:** this design changes nothing in recab. recab is an `Overlay` tool (`live_tools.rs:47`), copied into an A/B target by `recsetup --boot ab`, and it is not in `base.tar.zst`. Every delivery above runs through the recab a 1.0 machine already has, using only what 1.0 recab does today (`recab update` applying a release). No reinstall or manual step is needed for anything in this topic.
- **The index rule (A4.1)** protects 1.0 machines without touching them: it changes what the published index lists, and the 1.0 Recipe reads that index. The rollout order in A4 keeps the window shut.

## Verification

- **`catalog-apps`** (new install-tests scenario, both OSes, A/B and mutable; libvirt session VM):
  1. On an installed root, `sudo recipe install` each group in A1. On A/B, reboot into the other root.
  2. Assert each desktop entry exists.
  3. Assert `xdg-mime query default application/pdf` names the viewer, and that it names Firefox again after `recipe remove`.
  4. Assert each program starts offscreen and prints its version (`QT_QPA_PLATFORM=offscreen okular --version`, `mpv --version`, `thunderbird --headless --version`).
- **`update-then-install`** (extends topic 03's update scenario): from the 1.0 ISO, `recipe install okular` is refused with the new text only after the update. Before it, the entry is absent. After the update, the install succeeds.
- **`recipe index --check`** on the recipes repo, in its quick CI: no package group listed. Fail-before: run it on a recipes tree with `okular.rhai` and the current Recipe; it must list okular (today's gap), then fail with the new Recipe. `cargo xtask base groups <distro> --check` and `cargo xtask kernel nvidia-pins levitate --check` pass locally.
- **`nvidia-group`** (new install-tests scenario, LevitateOS, no NVIDIA hardware needed):
  1. Before the install, record the digest of `/usr/lib/modules/<release>/` and `modprobe --resolve-alias pci:v000010DEd00002484sv00001043sd00008870bc03sc00i00` (it names `nouveau`: the fail-before check).
  2. Install `nvidia-driver` into a VM.
  3. Assert: `modinfo -F signer` of each `.ko` equals the kernel's key; the same `modprobe --resolve-alias` now names `nvidia-drm`; `modprobe -n -v nvidia-drm` shows the install command; the nouveau blacklist is present; the `/usr/lib/modules/<release>/` digest is unchanged.
  4. Run `/usr/libexec/nvidia-kmod-load`. With no NVIDIA device, `nvidia.ko` refuses to bind but must load and unload cleanly; the scenario asserts `nvidia` appears in `/proc/modules`, which also proves the signature is accepted.
  5. The VM still reaches the login screen on virtio-gpu.
  6. `recipe remove nvidia-driver`; the alias names `nouveau` again.
  7. AcornOS: the `test all acorn` run is unaffected, since nothing shared changed. No AcornOS step is added.
- **Hardware checklist** (per release, topic 21's list; one Turing-or-newer card):
  - Plasma Wayland session, `nvidia-smi`, `vulkaninfo` 64- and 32-bit, one Steam game;
  - Secure Boot on with topic 12's chain: the module loads;
  - update to the next release: the driver still loads.
- **`ai-tool-launchers`** (local, network on):
  1. Install the five tools in user scope. On a 1.0 image, install them with the 1.0 Recipe from the published catalog (`recipe update codex` over an older copy), since that is how 1.0 machines get them.
  2. Run `<tool> --version` and one non-interactive call each (`codex exec --help`, `pi --help`, `opencode --help`, `muse --help`, `claude --version`) under `strace -f -e trace=execve,rename,openat,connect`.
  3. Assert: no execve of npm, bun, curl or an installer; no write or rename under the package directory; package file digests unchanged. Also assert that `pi update` runs `recipe update pi`.
  4. Record muse's network calls. Its details text is written from this result.
- **Colour** (Recipe e2e, non-root, quick; push or dispatch per topic 21):
  - `recipe hash F | cat` holds no `ESC[`;
  - under `script` (a pty), `recipe hash F` holds SGR codes;
  - `NO_COLOR=1` under `script` holds none;
  - `recipe install X 2>log` leaves no `ESC[` in `log` or in `worker.log`;
  - under `script`, `recipe install X` leaves no Recipe narration escape codes in `worker.log` (the worker never colours).

## Owner decisions

- **D1** Which apps are default? Recommended: the PDF viewer, image viewer and media player are default on both OSes; mail and office are optional.
- **D2** AcornOS PDF viewer: Papers (GTK 4, libadwaita already present through Simple Scan), Okular (pulls KDE Frameworks into LXQt) or mupdf (tiny, bare)? Recommended: **Papers**.
- **D3** AcornOS office: none, or Alpine's LibreOffice as an optional group? Decision 13 chose OnlyOffice, which AcornOS cannot run. Recommended: **offer LibreOffice as optional on AcornOS only**, because it is the only office suite AcornOS can run. If the answer is no, the website says AcornOS has no office suite.
- **D4** Leave package groups out of the public index, so groups come only with releases? Recommended: **yes**. It is the only change that keeps the 1.0 Recipe from installing mismatched pins.
- **D5** NVIDIA timing. Recommended: **B0 text in the next release; the driver (B1-B5) after topic 19's signing work lands and NVIDIA's open module builds on the pinned 7.3 kernel.**
- **D6** Build NVIDIA's open module in `kernel publish` and sign it with the kernel's throw-away key (recommended), or keep a long-lived module-signing key under topic 02? The first means a driver bump always rides a kernel publish.
- **D7** Supported NVIDIA GPUs: Turing and newer through the open modules only. Recommended: **yes**; older GPUs stay on nouveau, and the details say so.
- **D8** AcornOS NVIDIA: no proprietary driver; add NVK. Recommended: **yes** (factory-compatible only).
- **D10** pi: set `PI_SELF_UPDATE_COMMAND='recipe update pi'` so that `pi update` does the right thing? Recommended: **yes**. For a system-scope install, Recipe's own text then asks for root.
- **D11** Add a `--color` flag or honour `FORCE_COLOR`? Recommended: **no**. `NO_COLOR` plus the terminal check covers it.
- **D12** Thunderbird (and the viewers) get security fixes only through releases, as Firefox does. Recommended: **accept**, and add Thunderbird to topic 03's watch list.
- **D13** The worker's narration (a recipe's step lines) is plain even when the person watches a terminal, so no protocol field is needed and `worker.log` holds no escape codes. Recommended: **accept**. Only the coordinator's own lines are coloured.

(D9, the module-index choice, is settled by the review: `modprobe.d` alias and install lines, B3. The base keeps `modules.*`.)

## Dependencies and size

- **Needs:**
  - `03-security-update-process`: release cadence, watch list, release notes in the updaters;
  - `05-durable-pinned-inputs`: the Alpine pins of the new AcornOS groups rot like the rest; NVIDIA's `.run` URLs are durable;
  - `19-kernel-and-mac-hardening`: key lifecycle, `sig_enforce`;
  - `12-uefi-boot-chain-and-secure-boot`: lockdown under Secure Boot;
  - `04-source-and-licence-compliance`: GPL source offer for the shipped NVIDIA module; AGPL notice for OnlyOffice;
  - `15-mutable-updates-and-updater`: reaching mutable 1.0 systems;
  - `21-testing-and-ci`: new scenarios, hardware checklist, e2e on push.
- **Touches:** `07-recipe-catalog-trust` (index contents change; correction to its line 19) and `08-standalone-recipe-distribution` (Recipe release carries D).
- **Unblocks:** daily-driver item 18 (`production-readiness-audit.md:675`, REC-21/REC-26); REC-27's hardware run of Steam on NVIDIA.
- **Size:**
  - REC-32: S;
  - REC-36: S;
  - REC-21: M (six groups, OnlyOffice M on its own, mimeapps, index rule);
  - REC-26: B0 S, driver L (smaller than the first draft: no base or root-effects change).
  - **Topic overall: L.**

## Review response

- **Major: B3 assumed the builder runs root effects at image build; it does not.** Accepted. The builder only copies the recipe as text (`pipeline/source.rs:238-254`). B3 is rewritten: the base keeps `modules.*`, and root effects do not change.
- **Major: B3 would leave roots without an index (no driver, failed run, new kernel) and reaches AcornOS through shared files.** Accepted. Replaced by `modprobe.d` `alias` and `install` lines plus a load script, all shipped by the group (B3). No depmod, no base change, nothing shared with AcornOS. The D9 load-service fallback is gone.
- **Major: no way to pin `nvidia-driver.rhai` to the release's `nvidia-kmod`, nor to switch to the unavailable form; recipes cannot import `metadata.rhai`.** Accepted. Checked at `update_release.rs:135-154`. New B1a: `cargo xtask kernel nvidia-pins levitate` writes the generated module `recipes/nvidia-facts.rhai` (with `available`), `kernel publish` runs it, `--check` guards it, `--unavailable` is the override.
- **Minor: rollout order for A4 not stated.** Accepted. A4 now fixes the order: index rule and recipes-repo CI check, then the regenerated index, then the first new group recipe.
- **Minor: shared `launcher.rhai` is more than needed and untried for catalog packages on 1.0.** Accepted. Launchers are inline, as `claude-code.rhai:61-74`. The 1.0 scenario step is added anyway.
- **Minor: `colour` field grows the worker protocol; `worker.log` can still hold escape codes.** Accepted. The worker never colours; the protocol is unchanged (new D13).
- **Minor: blacklist may not hold if the initramfs loads nouveau; `nvidia-modprobe` setuid.** Accepted, both checked. The initramfs loads no DRM driver (`tools/recinit/src/modules.rs:50-83`), so the root's blacklist holds; the scenario asserts the alias resolution. Recipe refuses setuid files (`packages.rs:636-657`), so `nvidia-modprobe` ships 0755 and a udev rule runs it as root.
- **Brief fact: recab ships outside `base.tar.zst`.** Checked (`live_tools.rs:47`). Nothing here needs a new recab. Recipe is in the base (`live_tools.rs:49`), so its changes ride the release. Stated in "Installed 1.0 systems".
- **Brief fact: no unit tests.** The Verification section uses install-tests scenarios with fail-before steps, `--check` commands and the e2e colour checks only.
- **Also fixed while checking:** A4's installer check is settled. recsetup installs the default set from the medium's own recipes folder (`tools/recstrap/src/lib.rs:23-29`, `default_set.rs:1-20`), so no switch is needed. The NVIDIA modules move to `usr/lib/nvidia-kmod/<release>/` so the base's module tree and its manifest digest stay as they are.
