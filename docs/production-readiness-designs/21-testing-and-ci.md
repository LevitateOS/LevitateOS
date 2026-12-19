# Test and CI strategy: product builds, installer-driven scenarios, real hardware, GUI against real backends

Findings covered: OS-08 (high), ACO-11 (high), REC-05 (high), REC-10 (high), RDS-02 (high), RDS-03 (high), LEV-17 (medium), OS-17 (medium), OS-30 (medium), REC-13 (medium), REC-27 (medium), RAB-15 (low), LEV-21 (low)

Design only. Nothing here was built, booted or run.

## Problem

What is true today, read from the code.

### Nothing checks a product between "someone ran it once" and "it is published" (LEV-17)

- CI runs only `cargo xtask check` and `cargo xtask check tui` (`.github/workflows/ci.yml:55-57`). The file says products and VM scenarios are local and never in CI (`ci.yml:3-6`). That rule stays. The problem is that nothing local replaces it on a schedule or before a publish.
- `cargo xtask release publish` signs and uploads whatever ISO sits in the newest release folder of the checkout it runs in (`xtask/src/tasks/release.rs:165-242`, `newest_release_dir` at `:339-360`), or the folder given with `--dir` (`:166`, `:202-205`). It never asks whether a scenario passed on that ISO.
- A build keeps the last 5 runs of each release product (`RELEASE_RETENTION`, `distro/contract/src/runs.rs:18`), so an older release folder disappears after five more builds.
- The scenario cache already knows. Each run records a fingerprint with the ISO digest, the release manifest digest, the harness sources and the contract (`testing/install-tests/src/scenarios/mod.rs:1029-1057`). `cargo xtask status` turns that into pass, fail or stale (`mod.rs:490-536`). But it keeps only the newest run per scenario. It has no idea of modes (A/B, mutable) or flavours (base, desktop) as a matrix, so "every cell passed on this ISO" cannot be asked.
- The 1.0 verification note says lint edits landed after the build and "the ISOs were not re-verified for them" (`docs/release-readiness.md:22`). That is the "post-verification edits shipped unverified" part of LEV-17.
- Actions are pinned by tag, not by commit: `actions/checkout@v7`, `dtolnay/rust-toolchain@stable`, `oven-sh/setup-bun@v2` (`ci.yml:35,39,43`), `EmbarkStudios/cargo-deny-action@v2` (`license-check.yml:17`). Submodule workflows already pin the shared workflows by SHA (`tools/recipe/.github/workflows/ci.yml`, `@00996159…`), but not the actions inside them.

### Install scenarios skip the user's path (OS-08)

- `install` runs the tools directly over SSH: `recpart apply` without `--expect` (`testing/install-tests/src/scenarios/install.rs:60-69`), `recstrap --force` (`:73`), `recfstab >> fstab` (`:74-81`), and `recsetup apply` with `--root-password` only, no `--user` (`:102-108`, `:144-147`).
- The only check of the install screen is `install-pty.sh`. It proves the left pane runs a shell, the docs pane takes keys, and the fallback shell works (`test-scripts/install-pty.sh:49-77`). It never drives disk-plan, base-system or system-setup.
- The installed-system scenarios log in as root on serial (`scenarios/mod.rs:785-796`).
- They find their disk through `resolve_install_selected`, which lists only the `install` scenario's runs and requires `target_name == "install"`, the requested mode and the requested flavour (`scenarios/mod.rs:969-996`). A disk written by any other scenario is invisible to them.
- `login` checks only processes and service state: reclogind and the greeter run, console 7 is shown, no SDDM, a getty on tty1 (`test-scripts/login.sh:62-83`). Nobody logs in.
- The TUI apps already carry stories: steps of keys and the text that must show (`tools/tui/apps/install/system-setup/package.json`, `levitate.inspect.stories`). `cargo xtask check tui` replays them headlessly, but only against stand-in tools (`xtask/src/tasks/tui/check.rs:165-195`, `xtask/src/util/pty_capture.rs`).

### No logged-in session, no hardware (ACO-11)

- No scenario asserts Xorg/XLibre, lxqt-session, plasmashell, PipeWire or WirePlumber. `desktop-boot.sh:49-52` checks the live installer only. `login.sh` stops at the greeter.
- The reclogin README lists PAM, session start and the X server start of stages 2 and 3 as "written and compile-checked, never run" (`tools/reclogin/README.md:962-1000`).
- Both release notes say "Not yet verified on bare-metal hardware" and "Tested in virtual machines only" (`docs/website/src/releases/acornos-1.0.ts:25,31`, `levitateos-1.0.ts:25,31`).
- Neither desktop image ships `pw-cli`: `pipewire-utils` (Fedora) and `pipewire-tools` (Alpine) are in neither desktop lock (`distro/builder/os-recipes/sources/*-desktop-lock.rhai`). AcornOS ships `elogind`, which carries `loginctl` (`distro/variants/acorn/distro.toml:166`, `sources/acorn-apk-lock.rhai:67`).
- recqemu has no way to type into or look at the VM's screen. `tools/recqemu/src/libvirt.rs` has create, resume, destroy and `virsh` (`:199-330`), but no send-key or screenshot.

### The partition, install, update and recab code has no tests in CI (OS-17, OS-30, RAB-15)

- `cargo xtask check` runs `cargo check` and `cargo clippy` and parses guest scripts (`xtask/src/tasks/check.rs:21-47`). No `cargo test`. That is on purpose: CI runs only the quick checks (`ci.yml:3-6`), and AGENTS.md bans unit tests outside ginux (`AGENTS.md:25-26`) while it allows "focused integration, CLI, boot, install, or runtime checks" (`AGENTS.md:28`). A `cargo test` step was added to CI on 2026-11-11 and removed the same day for that reason.
- Black-box CLI suites that exist and run nowhere: `tools/recpart/tests/{integration_cli,plan_identity,loop_disk}.rs` (8 tests; `loop_disk` is `#[ignore]` and needs root, `loop_disk.rs:3,71`), `tools/recstrap/tests/{recstrap,recfstab,recsetup,recchroot}.rs` (27 tests; five in `recstrap.rs` are `#[ignore]` and need root, `:119-298`), `tools/recinit/tests/build_tiny.rs` (2 tests).
- `tools/recab` and `tools/recupdate` have no checks of their own (no `tests/`, no `#[test]`). recab's real check is the VM scenario `other-root` and the `verify-installation` call in `install.sh:66`.
- Some recab commands can run safely on the host: `recab compare --roots RUNNING OTHER` on two trees (`tools/recab/src/main.rs:66-73`) and `install-unit --root` (`:120-131`, default root `/`, so the root must always be given). `recab init` cannot. Its last step, `point_firmware`, takes `Target::running()` and, when the host is not A/B and efivarfs is writable, rewrites the host's own `LoaderEntryDefault` and clears `LoaderEntryOneShot` (`src/init.rs:66-87`, `target.rs:79-87`). As root on a UEFI build machine that would change how the build machine boots. So `init` and `verify-installation` stay VM checks.
- recupdate can be pointed at a local channel: `RECUPDATE_CHANNEL_URL`, `RECUPDATE_KEYS_DIR`, `RECUPDATE_STATE_DIR`, `RECUPDATE_RELEASE_FILE`, `RECUPDATE_CACHE_DIR`, `RECUPDATE_RELEASE_BASE_URL` (`tools/recupdate/src/release.rs:107,130,157,212`, `check.rs:10`, `fetch.rs:14`), and plain http is accepted when the channel itself is http (`fetch.rs:126-127`). The install scenario's channel module already signs a manifest with a throwaway key and serves it (`testing/install-tests/src/channel.rs:1-16`).
- `build-preflight` already is a scenario that runs on the host with no VM (`distro/contract/src/registry.rs:182-184`), so a host scenario has a model to follow.
- `license-check.yml` runs `cargo deny check licenses` only. `deny.toml` has an `[advisories]` section that nothing runs.
- The Qt Updater (`tools/gui/updater/`) is built only inside the image build (`distro/builder/os-recipes/desktop-apps.rhai:1-6`). No CI compiles it.

### Recipe tests do not run on push (REC-13) and the runtime has no recorded result (REC-05)

- Recipe's push CI calls the shared `rust-ci.yml`: build, clippy, fmt, MSRV (`.github/workflows/rust-ci.yml`). No test job. The 147 cases in `tools/recipe/tests/` run only in `managed-integration` on manual dispatch (`tools/recipe/.github/workflows/ci.yml`, `if: github.event_name == 'workflow_dispatch'`).
- Correction to the audit: almost every e2e case needs Ginux. `run_recipe` goes through `recipe_command`, which sets `--execution ginux` (`tests/e2e.rs:92-112`), and missing preconditions are failures by rule (`tests/e2e.rs:5-10`). Only `guard.rs` and `runtime_stage.rs` are stated to need neither root nor sudo (`tests/e2e.rs:16-17`). So "run non-root e2e on push" would cover a handful of cases, and it would add a test job to push CI, which the quick-checks rule forbids.
- REC-05 holds as the audit corrected it: `CHANGELOG.md:21` still ends "Unbuilt, never run.", `docs/ginux-public-lifecycle-migration.md:640-650` lists catalog installs, one OS part build and the standalone Fedora and Ubuntu installs as not verified, and `git describe` gives `0.2.0-52-g774d93c` (52 unreleased commits).

### The desktop apps have no CI and never met a real backend (REC-10, RDS-02, RDS-03)

- `tools/gui` (desktop-apps) has no `.github` folder. Its stories (`--shots`) run by hand against Python stand-ins: `recipe/fixtures/recipe`, `disk/fixtures/lsblk`, `disk/fixtures/recab`, `recab/fixtures/recab`.
- The Recipe app's system-software work is "compiled, nothing more"; it never ran with pkexec or real polkit (`tools/gui/recipe/README.md:464-510`). The `--try NAME` mode runs against the real `recipe` (`:423-427`), but only by hand.
- recdirstat never ran on a real desktop, against a real `lsblk`, or against a real two-root `recab compare`; LVM, LUKS and btrfs layouts were not tried (`tools/gui/disk/README.md:27-33`, `:386-410`).
- Images build the apps with `-DLEVITATE_STORIES=OFF` (`desktop-apps.rhai:33-36`), so the story mode is not on any installed system.
- The apps need Qt 6.5 (`disk/CMakeLists.txt:13`, `updater/CMakeLists.txt:14`). Ubuntu 24.04 runners ship Qt 6.4, so a CI job needs a newer distro container.
- The licence half of RDS-02 (no LICENSE files in desktop-apps) is the same root cause as REC-11 and RAB-04 and belongs to `06-repo-licences-and-trademark`. This design covers the CI half.

### Steam and codecs never ran (REC-27, LEV-21)

- `recipes/steam.rhai` and `recipes/codecs.rhai` were written on 2026-11-15 and 2026-11-16 and never run. Their pins are trust-on-first-use downloads (`steam.rhai:8-15`, `codecs.rhai:14-24`).
- `codecs.rhai:31-38` puts `/etc/ld.so.conf.d/ffmpeg-lib64.conf` in front, so the full libavcodec replaces the cut-down one for every program. A missing dependency there breaks video in every app.
- The website recommends LevitateOS "for 32-bit glibc workloads like Steam" (`docs/website/src/lib/variants.ts:84`).
- The recipe format has no "untested" mark. `ABOUT.details` is free text (`steam.rhai:59-64`).

## Constraints and prior decisions

- CI is quick checks only: static checks and compiles that take minutes (`ci.yml:3-6`). No `cargo test`, no root, no product, no VM in CI. Product builds, VM scenarios and the existing CLI suites run locally through `cargo xtask` and `testing/install-tests`. LEV-17's "self-hosted CI" fix and OS-17's and REC-13's "tests on push" fix are replaced here by a local gate.
- VMs are libvirt session domains (`testing/install-tests/src/qemu/session.rs:1-7`), visible in Cockpit.
- No unit tests (`AGENTS.md:25-26`). New checks are scenarios: VM scenarios, or host scenarios like `build-preflight` that drive the real binaries. Each new check carries a fail-before step: it first shows the bad case is refused, so a check that cannot fail is caught. No new `tests/` suites are written.
- No check may change the host it runs on: no firmware variables, no host bootloader, no host `/etc`. Commands that would (`recab init`, `recab copy`) run only inside a VM.
- recab is not in `base.tar.zst`. recsetup copies the live medium's recab into an A/B target at install time (`tools/recstrap/src/bin/recsetup/plan.rs:22`), and the builder puts it on the live overlay only (`distro/builder/src/pipeline/live_tools.rs:35-47`). An update leaves the installed recab alone. `14-ab-rollback-robustness` (D9) and `24-recab-contract-and-testing-hooks` (D5) move it into the base from 1.1 on. This design changes no recab code, so nothing here depends on that move, but the gate must be able to tell which recab an updated disk carries (part 2).
- Missing preconditions in Recipe e2e are failures, never silent skips (`tests/e2e.rs:8-10`).
- No feature calls a model or starts an agent. The gate is a plain program.
- Gates always have an override. Text gives facts and the way forward.
- The product builders discard their system part when the checkout changes mid-build. A scheduled run must not use the owner's working checkout.
- Long work is one blocking command, not something an agent polls.
- AcornOS stays musl; Steam and codecs stay LevitateOS-only.
- Installed 1.0 systems exist. Test code never ships to them, but recipe text and website claims do.

## Options considered

1. **Products and scenarios in GitHub Actions** (hosted or self-hosted runner). Rejected. It breaks the standing rule, hosted runners have no KVM for multi-hour scenario runs, and a self-hosted runner on the dev machine is the same machine with more moving parts (a GitHub agent, tokens, a second checkout model) and nothing gained.
2. **A cron line running `cargo xtask test all`**. Rejected. It tests whatever ISO is lying around, misses the desktop flavour and the A/B/mutable matrix (`registry.rs:259-261` leaves `desktop-boot` and `login` out of `test all`), and records nothing a publish can check.
3. **Make the scenario cache itself the gate** (publish reads `cargo xtask status`). Rejected as the only mechanism. The cache keeps one newest run per scenario, so an A/B run hides the mutable result. It stays the source of truth for a single cell. The gate adds the matrix on top.
4. **Drive the installed desktop through accessibility (AT-SPI) or xdotool**. Rejected. It needs extra packages on both images (AcornOS must stay small) and a test-only stack that real users never run. Typing through libvirt's virtual keyboard uses the same input path as a person.
5. **Ship the apps' story mode in the images to test against real backends**. Rejected. It puts test code on users' systems. A story build is compiled only for the scenario (see Design 6).
6. **Run all Recipe e2e on push with Ginux installed on the runner**. Rejected. `managed-integration` already shows this costs a Ginux build and a 1.3 GB image per run (`tools/recipe/.github/workflows/ci.yml`). It stays on dispatch and moves into the local gate.
7. **Pull the Steam and codecs recipes until hardware tests exist**. Rejected as the default. The recipes are opt-in. A clear "not yet run on real hardware" statement plus a VM install check is honest and keeps them available. Offered as **D8**.
8. **`cargo test` and a root job in push CI** (the first draft of this note). Rejected. It breaks the quick-checks rule (`ci.yml:3-6`), and new `tests/` suites for recab and recupdate lean toward what `AGENTS.md:25` bans. The same commands run every night in the local gate instead, and `cargo xtask check` shows a failed night (part 2).
9. **A seam that points `recab init` at a scratch firmware folder, so init can run on the host.** Rejected. An environment override in the root binary is what RAB-16 already flags as a hazard. `init` keeps running only inside VMs, where it already runs in every A/B `install`.

## Design

Six parts. Each can land on its own.

1. Quick checks on push (static checks and compiles only), plus host scenarios and the existing CLI suites in the local gate.
2. A local gate, `cargo xtask gate`, with a matrix file and a report.
3. Installer-driven and logged-in scenarios.
4. Release publish refuses an ISO the gate did not pass.
5. A verification ledger and a hardware checklist.
6. The desktop apps against real backends.

### 1. Quick checks on push, and host scenarios in the gate (OS-17, OS-30, REC-13, RAB-15, RDS-02, LEV-17 pins)

**1a. Push CI stays quick checks.** CI keeps calling only `cargo xtask check` and `cargo xtask check tui`, so local and CI stay the same. `cargo xtask check` gets two steps, both static and both seconds:

- `workflow pins`: every `uses:` line in every `.github/workflows/*.yml` of the superproject and of each submodule except `tools/ginux` (upstream's own CI, which we do not rewrite) is either a local path (`./…`) or `owner/repo[/path]@<40 hex>` followed by a `# vX` comment. The optional path admits the reusable-workflow references the submodules already pin correctly (`tools/recipe/.github/workflows/ci.yml:15,22`, `LevitateOS/LevitateOS/.github/workflows/rust-ci.yml@00996159…`). A tag fails with the file, the line and the fix: `cargo xtask pins actions --update`. The step also prints a note (not a failure) when a submodule pins a superproject shared workflow at a commit older than the file's last change, since a change to a shared workflow reaches a submodule only when its SHA pin is bumped.
- guest scripts parse: the list in `check.rs:136-156` also walks `testing/install-tests/test-scripts` and the new `testing/hardware`. Those scripts run under busybox on AcornOS too.

No `cargo test` step and no root job are added to CI. The CLI suites and root suites run in the local gate (1c), every night.

**Advisories** (D6). `license-check.yml` becomes `cargo deny check licenses advisories`. This is a static check of `Cargo.lock` against the advisory database, seconds long. A new advisory that does not apply is ignored in `deny.toml` with `id`, `reason` and a date, the override. The local gate runs the same check every night, so an advisory shows up even when nobody pushes.

**`cargo xtask pins actions --update`** resolves each `uses: owner/repo[/path]@vX` (or the tag in the trailing comment) to its commit with `gh api repos/{owner}/{repo}/commits/{tag}` and rewrites the line as `owner/repo[/path]@<sha> # vX`. It changes files only. The owner commits. No Dependabot: it opens pull requests, and the project does not use branches.

**desktop-apps CI** (RDS-02, REC-10, OS-30 Updater). New `tools/gui/.github/workflows/ci.yml`, two jobs, each in a container because Ubuntu's Qt is too old (D11). Both are compiles plus the apps' own story replays, the same kind of check `cargo xtask check tui` already runs in CI for the TUIs:

- `fedora` (`container: fedora:44`, glibc): install `cmake gcc-c++ qt6-qtbase-devel qt6-qtsvg-devel python3 procps-ng`, configure the top-level `CMakeLists.txt` with `-DLEVITATE_STORIES=ON`, build all four apps (the Updater included), then run each story offscreen: recipe-gui's full story, recab-gui's story, and disk-gui's story twice, with `fixtures/cmdline-ab` and with `fixtures/cmdline-single`. Each must end with its "all flows ended where they should" line. The pictures are uploaded as a CI artifact.
- `alpine` (`container: alpine:3.24`, musl): the same build with `-DLEVITATE_STORIES=OFF`, as the AcornOS image builds it. A compile check only.
- Actions pinned by SHA from the start.

**1b. Host scenario `host-tools`** (RAB-15, OS-30). A new scenario like `build-preflight`: no VM, no ISO, no root (`ScenarioId::HostTools`, key `host-tools`, input none). It builds `recab` and `recupdate` with `cargo build` as the user and drives the real binaries on temp trees under the run folder. It never runs a command that can change the host: before each command it checks that every path argument is under its run folder, and it refuses to start if one is not. Each check starts with its fail-before half, so a check that cannot fail is caught.

- recab `compare`: two trees under the run folder. First a planted difference must be reported (fail-before). Then equal trees; a changed file; an added and a removed file; a symlink target change; a mode change; a FIFO; a tree that uses recab's scratch name (`sync.rs:253` refuses it). The JSON is checked for the fields the recdirstat app reads.
- recab `install-unit --root <run>/tree --init systemd` and `--init openrc`: the started service, its enable link and the runtime policy are present, checked file by file. Fail-before: the same check on an empty tree must fail.
- recab on a non-A/B host, read-only commands only (`recab status --json`, `recab compare` without `--roots`): each exits with the stable state class and code of `src/error.rs:48-55`, and the text names the way forward. `recab copy` and `boot-other` are not run on the host.
- recupdate against a channel served on localhost, signed with a throwaway Ed25519 key by the existing `testing/install-tests/src/channel.rs` (no new crate). `check`: a valid channel gives `available.json`; a bad signature, a key not in `RECUPDATE_KEYS_DIR`, another OS id, a serial at or below the installed one, and an https archive address behind an http channel are each refused with their own sentence. `fetch` and `fetch-parts`: a part whose bytes do not match its sha256 is refused and not kept; a missing part names the `--parts-from DIR` way forward (the same text the install scenario checks, `install.rs:167-178`). `apply` is not checked here: it needs a real root and a real `recipe`, and the update scenario of `03-security-update-process` covers it in a VM.

**1c. Privileged host suites in the gate** (OS-17). The existing root suites of recpart (`loop_disk.rs`) and recstrap (the five `#[ignore]` cases in `recstrap.rs:119-298`) are run by the gate, not by CI. `cargo xtask check privileged` does it in a way that leaves the gate's build tree usable:

1. As the user: `cargo test --no-run --message-format=json -p recpart -p recstrap`, which builds the test binaries and lists their paths.
2. As root, each listed binary only: `sudo -n env TMPDIR=<run>/tmp <binary> --include-ignored`. Cargo itself never runs as root, so no `secure_path` problem and no root-owned build output.
3. Self-check afterwards: `find target <run> -user root` must print nothing. If it does, the step fails and names the files and the `sudo chown` line that fixes them.

`sudo -n true` is checked first, as product builds already require (`xtask/src/util/distro_builder.rs:47-55`). The non-root CLI suites of recpart, recstrap and recinit run in the same step as the user (`cargo test -p recpart -p recstrap -p recinit`). These suites drive the binaries from outside; they are the existing integration checks that `AGENTS.md:28` allows, not new unit tests.

**1d. Recipe** (REC-13). Push CI stays build, clippy, fmt and MSRV. The full e2e with Ginux runs every night in the gate (part 2, step 4). `managed-integration` stays on dispatch. A failed night shows up in every `cargo xtask check` (part 2, "How a failure is seen").

**1e. recab `verify-installation` gets a fail-before step in a VM** (RAB-15). `other-root` gains one step on its A/B disk: change one byte of a file in root B, run `recab verify-installation --root …`, expect a failure that names the file, then restore the byte and expect a pass. This is the check the first draft wanted from a host loop device, done where `init`'s firmware writes are harmless.

### 2. The local gate: `cargo xtask gate` (LEV-17, and the frame for everything below)

**One command, one report.** `cargo xtask gate run [--level nightly|release] [--kind full|relock] [--max-hours N] [DISTRO…]` runs to the end and exits with a summary. Nothing polls it. It does, in order, for each distro (default: all):

1. `git` facts: the commit, and whether the tree is clean. A dirty tree is refused unless `--allow-dirty`, which the report records.
2. Quick checks: `cargo xtask check`, `cargo xtask check tui`, `cargo deny check licenses advisories`.
3. Host checks: the `host-tools` scenario (1b) and `cargo xtask check privileged` (1c).
4. Recipe e2e with Ginux (`tools/recipe`, `cargo test --release --features test-hooks --test e2e --test library_backend --test image_producer`; the feature carries the hooks the `system_journal` cases need, `tests/e2e.rs`), with the Ginux tools, image and sudoers rule the host already has. If they are missing, the step fails and names `recipe runtime stage`.
5. Product builds: `cargo xtask build release <distro>` and the test products the matrix names. `build release` also builds `test-release`, so when this run just built `release` cleanly the gate records that `test-release` instead of building it again (only if it was created after the release build started). They start without the `RECIPE_*` and `GINUX_*` variables of step 4, so they have the part keys of an ordinary build. A product an earlier gate run built is reused when only test code changed since; `cargo xtask gate --help` has the rule.
6. The scenario cells of the matrix, those marked `early = true` first and otherwise in file order, each through the existing `install_tests::scenarios::run` with its mode, flavour and driver.
7. desktop-apps stories against stand-ins (the same commands as the CI job, built against the host's Qt).

A failed step does not stop the others, except that a scenario whose input did not get made is "missing", as `Outcome::Missing` already works (`scenarios/mod.rs:155-160`).

**The matrix**, committed as `testing/gate.toml`. Cells marked `early = true` run first, then the others; both in file order. Every consumer comes after the producer of its input: an installed-system cell after an `install` cell with the same mode, flavour and (when it asks for one) driver. `cargo xtask check` parses the file and fails when a consumer has no producer above it, naming both lines.

```toml
# What the gate runs. Cells marked early run first, the rest in this order; a consumer follows its producer.
[levels.nightly]
products = ["release", "test-release", "test-install-base"]
cells = [
  { scenario = "build-preflight" },
  { scenario = "host-tools" },
  { scenario = "test-install-base" },   # also runs the test-live-ssh script on the same boot
  # base flavour, driven by the tools (fast; feeds other-root)
  { scenario = "install",             mode = "ab" },
  { scenario = "test-installed-boot", mode = "ab" },
  { scenario = "automated-login",     mode = "ab" },
  { scenario = "runtime",             mode = "ab" },
  { scenario = "other-root",          mode = "ab" },
  { scenario = "install",             mode = "mutable" },
  { scenario = "test-installed-boot", mode = "mutable" },
  # desktop flavour, driven through the install screen (the person's path)
  { scenario = "desktop-boot" },
  { scenario = "install",             mode = "ab",      flavour = "desktop", driver = "ui" },
  { scenario = "login",               mode = "ab",      flavour = "desktop" },
  { scenario = "session",             mode = "ab",      flavour = "desktop" },
  # The desktop is installed once, in A/B: the mutable install differs only below the desktop,
  # and the base mutable cells cover that.
]

[levels.release]
extends = "nightly"
cells = [
  { scenario = "apps-real",        mode = "ab",      flavour = "desktop" },
  { scenario = "apps-real",        mode = "mutable", flavour = "desktop" },
  { scenario = "optional-recipes", mode = "mutable", flavour = "desktop", distro = ["levitate"] },
  # added by their own topics when they land:
  # update (03), guest-session (10), install-guards (16), release-media (11), A/B robustness (14)
]

[hardware]                 # part 5
full   = "required"        # every machine machines.toml marks required for the OS
relock = "one"             # one required machine, boot-and-login lines only
```

Other topics add their scenarios here. The gate needs no code change for that.

**The `driver` field** is how the installer-driven runs feed the installed-system scenarios (part 3b). `install --driver ui` is a mode of the existing `install` scenario, not a new scenario, so its disk is an `install` run and `resolve_install_selected` (`scenarios/mod.rs:969-996`) finds it unchanged. The run manifest records `driver: "ui"` or `driver: "tools"` (missing means tools, which is what every run written so far did). The resolver gains one filter: a scenario that declares `needs_driver = ui` in the registry (`session`, `apps-real`) accepts only `driver: "ui"` runs, because only those have the user `scenario`. Every other installed-system scenario accepts either. When no matching run exists, the scenario is "missing" with the line: "session needs a desktop install made through the install screen; run `cargo xtask test install <distro> --flavour desktop --driver ui --mode ab` first."

**The report** lives in one fixed place, outside any checkout: `~/.local/state/levitate-gate/reports/<UTC timestamp>-<short commit>/report.json`, plus `report.md` for people. Paths in it are absolute, so any checkout can read it.

```json
{
  "level": "release", "kind": "full",
  "commit": "<40 hex>", "dirty": false,
  "worktree": "/home/<user>/Projects/LevitateOS-gate",
  "started": "2026-12-08T01:00:00Z", "finished": "2026-12-08T06:12:00Z",
  "steps": [ { "name": "cargo xtask check", "status": "pass", "log": "logs/check.log" } ],
  "products": [ { "distro": "levitate", "product": "release", "status": "pass",
                  "release_dir": "/home/<user>/Projects/LevitateOS-gate/.artifacts/out/levitate/releases/release/<run>",
                  "iso_sha256": "<hex>", "release_serial": 2 } ],
  "cells": [ { "distro": "levitate", "scenario": "session", "mode": "ab", "flavour": "desktop",
               "status": "pass", "run": "<scenario run dir>", "fingerprint": "<as recorded>",
               "evidence": "<the scenario's own evidence line>" } ],
  "facts": { "recab_on_updated_disk": "1.0 binary kept (recab is not in base.tar.zst)" },
  "overrides": []
}
```

Statuses are the scenario harness's own: pass, cached, fail, missing, not-run, skipped. `cached` counts as pass only when the newest finished run of the same scenario, mode, flavour and driver passed with the same fingerprint, which the harness checks; the cell names that run.

`facts.recab_on_updated_disk` is filled when the `update` cell of `03` has run: it compares `recab --version` in both roots of the updated disk with the release's own recab. Until `14` (D9) moves recab into the base, it reads "1.0 binary kept"; after, it must read "release binary in both roots", and the update cell fails otherwise. So the gate shows, per release, whether an update delivered recab.

**Other subcommands:**

- `cargo xtask gate status`: prints the newest report's summary: the commit, each failing cell with its evidence and log path, and the command to rerun one cell (`cargo xtask test <scenario> <distro> --mode … --flavour … [--driver ui]`).
- `cargo xtask gate check <distro> [--dir <release folder>]`: the publish check (part 4).
- `cargo xtask gate timer install|remove`: writes or removes the systemd user units (below).

**Where and when it runs** (D1, D2):

- A systemd user timer on the build machine, `~/.config/systemd/user/levitate-gate.timer`, `OnCalendar=*-*-* 01:00`, `Persistent=true`. The service runs `cargo xtask gate run --level nightly --max-hours 7` in a dedicated worktree, `~/Projects/LevitateOS-gate` (a detached worktree, not a branch), never in the owner's checkout. Before each run it does `git fetch`, `git checkout --detach origin/main` and `git submodule update --init --recursive`.
- It skips the night when `origin/main` has the same commit as the last finished report. The skip is logged in the journal.
- A lock file (`$XDG_RUNTIME_DIR/levitate-gate.lock`) stops a second run. If the owner starts a manual build in the gate worktree, the gate waits; it never touches the main checkout.
- Product builds already need `sudo -n true` to work (`xtask/src/util/distro_builder.rs:47-55`). The gate checks it first and fails with that sentence.
- The worktree has its own `.artifacts`, so disk use roughly doubles. The gate keeps the last 14 reports, and never deletes a report that a ledger entry (part 5) names. Release folders follow the existing retention of 5 runs per product (`runs.rs:18`).

**How long it takes** (D2). Not measured as a whole; estimated from the run manifests on the build machine (2026-11-18 runs):

| Work | Seen | Per distro, nightly |
|---|---|---|
| `release` product build, system part cached | 26 min (both distros) | 30-60 min for the four products |
| Same, system part rebuilt (kernel or base change) | about 5 h for both ISOs (2026-11-12) | 2.5-3 h |
| Desktop `install`, tools-driven | 8-44 min | — |
| `install --driver ui` (desktop) | not run yet; assume like a desktop install plus typing | 2 × 15-45 min |
| Base installs, boot, login, runtime, other-root | 0.2-5 min each, installs about 10 min | 30-40 min |
| `login`, `session`, `desktop-boot` | under 1 min seen for login; session assumed 5 min | 10-15 min |
| Host checks, Recipe e2e | not measured; Recipe e2e assumed 20-40 min | 30-50 min |

So a nightly run is about 2.5-4 h per distro when the system part is cached, both distros 5-8 h. A night that rebuilds the system part can take 10-14 h. Three rules keep it off the owner's day:

- `--max-hours 7` (the timer's default): when the limit is reached, the gate starts no new cell. Unstarted cells are `not-run` with "time limit reached", and the report is not a pass. A running cell is finished, not killed.
- When the previous night ran out of time, the next night runs the distro that was cut first.
- The release level has no limit. It is run by hand before a publish, or by the weekly timer (D2) on Saturday night so it can run into Sunday.

**How a failure is seen:**

- `report.md` and the journal (`journalctl --user -u levitate-gate`).
- `cargo xtask check` in any checkout prints one line when the newest gate report failed or was cut short: `note: the nightly gate failed on <commit> (2 cells); see cargo xtask gate status`. It reads `~/.local/state/levitate-gate/last.json`, which the gate writes. It does not fail the check.
- `notify-send` when a desktop session is present.

### 3. Installer-driven and logged-in scenarios (OS-08, ACO-11)

**3a. A story replayer that works over SSH.** The step runner of `xtask/src/tasks/tui/check.rs:165-195` and `xtask/src/util/pty_capture.rs` move into `testing/install-tests` (as `src/story.rs` and `src/pty.rs`), because xtask already depends on install-tests. `PtySession` takes any command. Headless checks run the app; the scenario runs `ssh -tt root@guest <launcher>`. The vt100 screen and the expect logic are the same code. `cargo xtask check tui` calls the moved code.

Stories gain one optional field, `"real": true`, and `{placeholders}` in keys that the scenario fills (`{disk}`, `{user}`, `{password}`, `{hostname}`). A real story is never replayed against stand-ins. `cargo xtask check tui` checks that real stories parse and that every placeholder is one the scenario knows.

**3b. `install --driver ui`: the install scenario driven through the install screen.** Not a new scenario: a second driver of `install`, so its disk is an ordinary `install` run that every installed-system scenario can find (part 2, "The `driver` field"). Input: the release ISO for flavour desktop, as `install --flavour desktop` already takes (`registry.rs:207-218`), or `test-release` once `11-live-media-hardening` lands, which keeps the test hooks off release media. Mode from `--mode`.

1. Boot the ISO, SSH in as the harness does today.
2. Replay the real stories of the install screen, in order, on one SSH PTY: disk-plan (pick the VM's disk, the mode, confirm with the disk's name as recpart's plan requires), base-system, then the boot-setup page that `16-installer-flow-safety` adds, then system-setup: keyboard, time zone, language, hostname, a root password, and a user `scenario` with a password, made an administrator.
3. After each app, check the install state file the apps write (`INSTALL_STATE`, `@levitate/install-state`) over a separate SSH connection, as `install-pty.sh:41-48` already does for its markers. Typed text that only echoes cannot pass. Fail-before: the state file is read once before the first key, and the check must see it without the step's marker.
4. Run the same post-install checks the tools driver runs (`install.sh`, including `recab --json verify-installation` on A/B, `install.sh:66`).
5. Power off. The run manifest records `install_mode`, `flavour` and `driver: "ui"`.

The tools driver stays the default. It is fast, it covers the base flavour, and it is the input for `other-root`. The ui driver covers the person's path.

**The test password.** The scenario uses one fixed throwaway password, `scenario-test-only`, named in `testing/install-tests/README.md` as such. It exists only on scenario disks. The harness still replaces it with `***` in every captured log (serial, SSH, story transcript) before the log is written, so a log copied into a bug report carries no password.

**3c. New scenario `session`** (`ScenarioId::Session`, `needs_driver = ui`). Input: an `install` run of flavour desktop made with `driver: "ui"`, the run that created the user `scenario`. Steps:

1. Boot the installed disk. Wait for the greeter as `login.sh` does.
2. Type the login through the VM's keyboard, the way a person does. New `recqemu::libvirt::Domain::send_keys(&[&str])` (wraps `virsh send-key --codeset linux`) and `Domain::screenshot(path)` (wraps `virsh screenshot`). The key sequence follows the greeter's focus order (`tools/reclogin/README.md:380-383`): Enter on the user in the list, the password, Enter. A screenshot is saved before and after into the run folder.
3. Over serial, as root, wait up to 120 s and assert, by `/proc/*/exe` and uid as `login.sh` already does. Only programs both images ship are used: `loginctl` (systemd on LevitateOS, elogind on AcornOS, `acorn-apk-lock.rhai:67`), `ps`-free `/proc` reads, `test -S`.
   - a session for the uid of `scenario` in `loginctl list-sessions`; `XDG_RUNTIME_DIR=/run/user/<uid>` exists;
   - LevitateOS: `kwin_wayland` (or `kwin_x11` if the session list picks X11) and `plasmashell` run as `scenario`;
   - AcornOS: the XLibre server and `lxqt-session` run, and `lxqt-panel` runs as `scenario`;
   - `pipewire` and `wireplumber` run as `scenario`, and the socket `/run/user/<uid>/pipewire-0` exists (`test -S`). `pw-cli` is not used: neither image ships it, and adding it only for a test would grow AcornOS;
   - no `reclogin-greeter` is left on console 7.
   Fail-before: the same assertions run once while the greeter is still showing, before any key is typed, and must fail (no session for `scenario`). A check that passes before login is a broken check.
4. As `scenario`, over a `su - scenario -c` shell on serial: `sudo -n true` fails (a password is required) and the password on stdin to `sudo -S true` succeeds (LevitateOS sudo, AcornOS doas, whichever the image sets). The password is masked in the log as above.
5. A wrong password: log out (`loginctl terminate-user scenario`), type a wrong password, check that no session starts and the greeter is still up.

The scenario fails with the step, the missing process and the screenshot path. AcornOS without XLibre support for the VM's display shows up here as a named failure, not a hang.

**3d. `login` and `test all`.** `login` stays as the cheap greeter check, and accepts a desktop install of either driver. `session` and `install --driver ui` are not in `test all` (`registry.rs:250-261` already leaves desktop scenarios out); the gate matrix runs them by name.

### 4. Release publish checks the gate (LEV-17)

`cargo xtask release publish` (`release.rs:165`) gets a first step, `gate`, before `manifest`. It never hopes that two builds give the same ISO bytes. It publishes the folder the gate itself built and checked.

- Without `--dir`: publish no longer picks the newest folder of its own checkout. It reads the newest `release`-level report under `~/.local/state/levitate-gate/reports/` that lists this distro with a passing product, and publishes that product's `release_dir`. The ISO's sha256 is computed again and must equal the report's `iso_sha256` (nothing changed the folder since).
- With `--dir`: the ISO's sha256 must equal the `iso_sha256` of some release-level report. A folder no report built fails.
- Every cell for that distro in that report must be pass or cached. The report must be clean (`dirty: false`).
- The report's `kind` sets the hardware rule from `testing/gate.toml` `[hardware]`: `full` needs a ledger entry (part 5) for this OS and version on every machine `machines.toml` marks required; `relock` needs one entry, on any required machine, with the boot-and-login lines.
- The gate decides `kind` from facts, not only from what the owner types. `--kind relock` is accepted only when, against the commit recorded in the last published `release.json` `verification` block, the kernel version is the same and nothing changed under the installer and desktop inputs (`tools/tui`, `tools/recpart`, `tools/recstrap`, `tools/reclogin`, `tools/gui`, the desktop recipes and the desktop lock). Otherwise the gate says which path changed and runs as `full`. When the last published release has no `verification` block (1.0), the first release is `full`. Override: `--kind relock --force-kind "<reason>"`, recorded in the report.
- If the folder is gone (retention removed it), publish says so and names the rerun: "The release folder of report … was removed by run retention; run `cargo xtask gate run --level release levitate` again."
- On failure it prints what is missing: "No release-level gate report covers this ISO (sha256 …). Run `cargo xtask gate run --level release levitate` on a clean tree, then publish." Or: "session (ab, desktop) failed in report …: <evidence>." Or: "No hardware record for LevitateOS 1.1 on intel-laptop; fill testing/hardware/checklist.md and run `cargo xtask gate record-hardware`."
- Missing-hardware override: `--allow-missing-hardware "<reason>"`. It waives only absent hardware records: the gate report must still be finished and passed, and an existing record with a failed, blank or unrecognised line still refuses. It prints a warning and adds to the signed `release.json`: `"verification": { "gate": "pass", "kind": "full", "report": "<report id>", "commit": "<40 hex>", "hardware": { "records": "missing", "reason": "…", "machines": ["…"] } }`, where `commit` is the one the release was built from; a `tested_commit` follows when the gate reused the release for a later commit that differs only in test code. recupdate does not use `deny_unknown_fields` (no match in `tools/recupdate/src`), so 1.0 systems read the manifest unchanged. `02-release-key-and-channel-trust` (OS-29 provenance) may fold this field into its provenance block.
- An urgent security release takes the `relock` path: VM gate plus one machine. If even one machine cannot be reached in time, `--allow-missing-hardware "security fix for CVE-…; hardware line to follow"` publishes, and the manifest says so.

`cargo xtask release recipe --publish` gets the same kind of check. It requires a gate report (any level) with the Recipe e2e step passing for the same Recipe commit, plus the standalone scenarios of `08-standalone-recipe-distribution` (its D10). Override: `--allow-untested "<reason>"`, recorded in that design's `provenance.json`.

### 5. Verification ledger and hardware checklist (ACO-11, REC-05, RDS-03, REC-27, LEV-21)

**Ledger.** `testing/verification/` is committed and holds what was proven, where people and the website can cite it:

- `testing/verification/gate/<os>-<version>.json`: a copy of the release-level report's summary (commit, ISO sha256, cells and statuses), written by `cargo xtask gate record --report <id>` from `~/.local/state/levitate-gate/reports/<id>`. The owner commits it with the release (D10). The gate itself never commits, and never deletes a report a ledger entry names.
- `testing/verification/hardware/<os>-<version>/<machine>.md`: one filled checklist per machine.
- `testing/verification/recipe/<version>.json`: Recipe e2e and standalone scenario results for a Recipe release (REC-05).

**Hardware checklist** (D4). `testing/hardware/machines.toml` names the machines and which are required. A `full` release needs every required machine; a `relock` release needs one of them, with the boot-and-login lines only (part 4):

```toml
[[machine]]
id = "intel-laptop"     # e.g. a ThinkPad with Intel graphics and Intel Wi-Fi
required_for = ["levitate", "acorn"]
[[machine]]
id = "amd-laptop"       # AMD CPU and graphics
required_for = ["levitate", "acorn"]
```

`testing/hardware/checklist.md` is the template. Each line is a step and a result (pass, fail, n/a with a note):

- Boot the release ISO from USB in UEFI mode; the install screen shows at the native resolution.
- Install with the install screen, A/B. Log in through reclogin with the created user.
- Session: the desktop starts (Plasma on LevitateOS, LXQt on XLibre on AcornOS); the panel shows; an app opens.
- Wi-Fi: connect to a WPA2 network; after `01-per-machine-state` lands, it is still saved after a reboot.
- Sound out through speakers and headphones; the volume keys work; the mic records.
- Suspend by lid close and resume; suspend from the menu.
- Brightness keys; an external screen by HDMI or USB-C.
- Bluetooth: pair a device; Bluetooth audio (AcornOS limit noted in ACO-15).
- The three apps against the real system: in Recipe, install a program "for everyone" through the real polkit password prompt; in Recab, boot the other root and come back; in Recdirstat, the disk page and a real A/B compare after the Recipe change.
- LevitateOS only: `recipe --system install codecs` into the other root, boot it, play an H.264 video in Firefox and in the video player. `recipe --system install steam`, start Steam, log in, run one native game and one Proton game.
- AcornOS: XLibre on Intel and on AMD graphics. NVIDIA (nouveau) as n/a unless a machine has it.

**Collector.** `testing/hardware/collect.sh` (POSIX sh, runs under busybox) writes a plain text report next to the checklist: os-release and `release.json` serial, kernel, CPU model and microcode revision (`/proc/cpuinfo`), `/sys/devices/system/cpu/vulnerabilities/*`, PCI and USB devices with their bound drivers (read from `/sys/bus/*/devices/*/`), failed firmware loads (`dmesg` as root), failed services, `/proc/asound/cards`, DRM connectors and their status, power supplies, and the session processes. It only reads; it sends nothing anywhere. It is run from a copy of the repo (USB stick or a raw GitHub download), not shipped in the images (D9).

`cargo xtask gate record-hardware <os> <version> <machine> <filled checklist> <collector report>` checks that every line has a result and copies both into the ledger.

**Steam, codecs and the website claim** (REC-27, LEV-21, D8):

- New scenario `optional-recipes` (LevitateOS only; on AcornOS it returns `Skipped("Steam and codecs are LevitateOS recipes; AcornOS (musl) has no build of them")`). On a mutable desktop install with network:
  - `recipe --system install codecs`; then `ldconfig -p` maps `libavcodec.so.63` to `/usr/lib64/ffmpeg/`; `ldd /usr/lib64/ffmpeg/libavcodec.so.63` has no "not found"; `recipe --system remove codecs` restores the old mapping and leaves no `ffmpeg-lib64.conf`.
  - `recipe --system install steam`; `/usr/bin/steam` exists; the 32-bit loader `/usr/lib/ld-linux.so.2` and `libGL.so.1` (32-bit) are present; the udev rules are in place; as `scenario`, `steam --version` (or the bootstrap unpack into `~/.local/share/Steam`) succeeds within a time limit. A game is not run in the VM.
  - Network to Valve and RPM Fusion is needed. Without it the scenario fails with "needs network to repo.steampowered.com:443 and download1.rpmfusion.org:443".
- Until the hardware checklist has a passing Steam and codecs line, both recipes' `ABOUT.details` end with: "Not yet run on real hardware; tested in a virtual machine only." The website line at `variants.ts:84` changes from "32-bit glibc workloads like Steam" to "32-bit glibc programs (a Steam recipe is available; it has not been run on real hardware yet)". When a hardware entry passes, both sentences are removed in the same commit as the ledger entry.

### 6. The desktop apps against real backends (REC-10, RDS-03)

**A story build for the scenario only.** `distro/builder/os-recipes/desktop-apps.rhai` takes one more input, `stories` (`"on"` or `"off"`, default `"off"`), and passes `-DLEVITATE_STORIES=ON|OFF`. The builder renders a second tree, `desktop-apps-stories`, in the same apps-build root, so it links the same Qt and C library the image ships. It is cached like any recipe output and built only when a gate level or a by-name `apps-real` run needs it. It never goes into an image or a prebuilt release.

**New scenario `apps-real`** (`ScenarioId::AppsReal`, `needs_driver = ui`). Input: a desktop `install` run made with `driver: "ui"` (A/B or mutable), so the user `scenario` exists. The harness copies the story build into `/run/apps-real/` on the installed system. For the run only, it adds a polkit rule `00-apps-real.rules` that returns `polkit.Result.YES` for the user `scenario` and only for the actions in `org.levitateos.recipe.policy`, `org.levitateos.recab.policy` and `org.levitateos.updater.policy` (D12). So the real `pkexec`, the real policy files and the real root helper run; only the password dialog is skipped. Where the rule goes:

- Mutable: `/etc` is writable. The rule is written to `/etc/polkit-1/rules.d/` and removed at the end.
- A/B: `/etc` is read-only. First choice: `/run/polkit-1/rules.d/`, if the image's polkitd reads that folder. Fallback: the harness makes a folder under `/run`, copies every rule already in `/etc/polkit-1/rules.d/` into it, adds the test rule, and bind-mounts it over `/etc/polkit-1/rules.d`. The system's own rules stay in force.
- Either way, polkit is restarted after the rule is placed and again after it is removed (`rc-service polkit restart` on AcornOS, where polkit is an OpenRC service, `installed-system.rhai:113-117`; `systemctl restart polkit` on LevitateOS, where it starts on D-Bus demand). polkitd watches the folder it opened, so a bind mount alone may go unseen.
- Self-check before the apps run: `pkcheck --action-id <one recipe action> --process <a shell of scenario>` must answer yes. Fail-before: the same `pkcheck` runs once before the rule is placed and must answer no (it would ask for a password). After removal and restart, it must answer no again, so the run leaves the system as it found it. If the first choice gives no yes, the harness takes the fallback and says which path it used in the evidence line.

Each app runs offscreen as `scenario`:

- **Recipe** (REC-10): `recipe-gui --shots OUT --try <small recipe>` against the real `/usr/bin/recipe`, with `RECIPE_GUI_ROOT_HELPER` unset so the app uses `pkexec`. Then the same "for everyone": on A/B the program lands in the other root (`/run/recab/other`) and the booted root is unchanged; on mutable it lands in the running root. Then remove. The scenario checks the receipts on disk, not only the app's own last line.
- **Recab**: `recab-gui --shots OUT` against the real `recab status` on A/B; on mutable the Updater's story (it has none today: one is added, see Changes) against the real `recupdate check --json` pointed at the scenario's local channel.
- **Recdirstat** (RDS-03): `disk-gui --shots OUT` against the real `lsblk` and the real two-root `recab compare` on A/B, after the Recipe step left a known difference in the other root. The story must find that difference. The VM also gets a second, small disk prepared on the host with `guestfish` (no root needed): an LVM volume group, a LUKS2 container and a btrfs filesystem with two subvolumes. The disk page must list each by its label or filesystem without an error. If `guestfish` is missing on the host, that step is "missing" with the fix `dnf install guestfs-tools`.
- A failing `lsblk`: `PATH` is pointed at a wrapper that exits 1; the disk page must show the error sentence, not a blank page.

The pictures and the apps' story logs go into the run folder. The real polkit dialog, a real display and real hardware stay on the hardware checklist (part 5).

## Changes by component

| File or module | Change |
|---|---|
| `.github/workflows/ci.yml` | Actions pinned by SHA. No new job. |
| `.github/workflows/license-check.yml` | `check licenses advisories`; action pinned by SHA. |
| `.github/workflows/rust-ci.yml`, `detect-changes.yml`, `bun-ci.yml` | Actions pinned by SHA. Each submodule's SHA pin of these files is bumped in the same round (`pins actions` notes stale ones). |
| `deny.toml` | `[advisories]` gets an `ignore = []` list with a comment on the format (id, reason, date). |
| `xtask/src/tasks/check.rs` | Steps: workflow pins (`owner/repo[/path]@sha`, `tools/ginux` excluded), guest scripts also under `testing/`, `testing/gate.toml` producer order. A `privileged` sub-check (build as user, run test binaries with `sudo -n`, root-owned-file self-check). A one-line note when the last gate report failed. No `cargo test` step. |
| `xtask/src/tasks/gate.rs` (new) | `gate run` (with `--kind`, `--max-hours`), `status`, `check`, `record`, `record-hardware`, `timer install/remove`. Reads `testing/gate.toml`, writes `~/.local/state/levitate-gate/reports/…`. |
| `xtask/src/tasks/pins.rs` (new) | `pins actions [--update]`. |
| `xtask/src/tasks/release.rs` | `publish` runs the gate check first and, without `--dir`, publishes the `release_dir` of the newest passing release-level report; `--allow-missing-hardware REASON`; writes `verification` (with `kind`) into `release.json`. `release recipe --publish` checks the Recipe e2e step. |
| `xtask/src/tasks/tui/check.rs`, `xtask/src/util/pty_capture.rs` | Move into install-tests; xtask calls them. Real stories are parsed, not replayed. |
| `testing/gate.toml` (new) | The matrix, in producer-before-consumer order, and the `[hardware]` rule per release kind. |
| `testing/install-tests/src/story.rs`, `src/pty.rs` (new) | Story replay over any command, SSH included. Password masking in captured logs. |
| `testing/install-tests/src/scenarios/install.rs` | A second driver, `--driver ui`, that replays the real install-screen stories; the manifest records `driver`. |
| `testing/install-tests/src/scenarios/mod.rs` | `resolve_install_selected` (`:969-996`) filters on `driver` for scenarios that need the ui driver; the "missing" line names the producer command. |
| `testing/install-tests/src/scenarios/host_tools.rs`, `session.rs`, `apps_real.rs`, `optional_recipes.rs` (new) | The four new scenarios (one host, three VM). `host_tools.rs` reuses `channel.rs` as it is. |
| `testing/install-tests/src/scenarios/other_root.rs` | One more step: a changed byte in root B makes `recab verify-installation` fail and name the file; restored, it passes. |
| `testing/install-tests/test-scripts/session.sh`, `apps-real.sh`, `optional-recipes.sh` (new) | Guest-side checks, POSIX sh, only programs both images ship. |
| `testing/install-tests/README.md` | Names the throwaway test password. |
| `distro/contract/src/registry.rs` | `ScenarioId::{HostTools, Session, AppsReal, OptionalRecipes}` with key, title, summary, input, and `needs_driver` for `session` and `apps-real`; none in `test all`. `driver` in the run manifest (`runs.rs`). |
| `tools/recqemu/src/libvirt.rs` | `Domain::send_keys`, `Domain::screenshot`. |
| `tools/tui/apps/install/*/package.json` | One real story each (`"real": true`, placeholders). |
| `tools/gui/.github/workflows/ci.yml` (new) | Fedora build with stories run offscreen; Alpine compile. |
| `tools/gui/updater/src/shots.*` (new) | A story for the Updater against a stand-in `recupdate`, like the other three apps have. |
| `distro/builder/os-recipes/desktop-apps.rhai`, builder | Input `stories`; a `desktop-apps-stories` tree for scenarios only. |
| `testing/hardware/` (new) | `machines.toml`, `checklist.md`, `collect.sh`, `README.md`. |
| `testing/verification/` (new) | The ledger folders, with a README on what goes where. |
| `recipes/steam.rhai`, `recipes/codecs.rhai` | One sentence at the end of `ABOUT.details` until hardware passes. |
| `docs/website/src/lib/variants.ts:84` | The Steam sentence softened. |
| `tools/recipe/CHANGELOG.md`, `docs/ginux-public-lifecycle-migration.md` | "Unbuilt, never run" replaced by a pointer to the ledger entry, once the gate has a passing Recipe record (REC-05). |
| `docs/release-readiness.md` | The release procedure names `cargo xtask gate run --level release`, the release kind and the hardware ledger. |

No new `tests/` folder in recab, recupdate or Recipe. No recab, recupdate or Recipe code changes.

## Installed 1.0 systems

- The gate, the scenarios, the ledger and CI never ship. Installed systems see none of it.
- No recab code changes here, so the fact that recab is outside `base.tar.zst` costs this design nothing. The gate reports it per release (`facts.recab_on_updated_disk`, part 2), so nobody can claim an update delivered a new recab when it did not. Until `14-ab-rollback-robustness` (D9) lands, a recab fix reaches a 1.0 system only by a reinstall or a manual copy of `/usr/bin/recab` from the new medium into both roots; this design adds no recab fix, so that is information for those designs, not a step here.
- The `verification` field in `release.json` is read by nobody on the system and ignored by 1.0's recupdate, which accepts unknown fields. The next signed release carries it.
- The Steam and codecs sentences are recipe text. Installed systems get them with the next catalog refresh (how Recipe updates its catalog is `07-recipe-catalog-trust`). Nothing is reinstalled.
- The website change deploys with the website.
- 1.0 systems were never covered by the ui-driven install, `session` or hardware runs. The update scenario of `03-security-update-process` starts from the published 1.0 and goes into the release level of the gate. After an update, `session` runs on that updated disk too, so "a 1.0 machine, updated, still logs in" is a gate cell, not a hope. For that, the 1.0 start disk is made with `--driver ui` from the published 1.0 ISO, so it has the user `scenario`. One hardware machine per OS is also updated from 1.0 (a checklist line) once per release.

## Verification

How each finding is shown solved:

| Finding | Proof |
|---|---|
| LEV-17 | A nightly report exists for the newest `origin/main` commit with all nightly cells passing. `release publish` with no passing release-level report refuses with the sentence in part 4; with `--allow-missing-hardware` it publishes and the manifest says so. `cargo xtask check` fails on a tag-pinned `uses:` line and accepts the existing `…/rust-ci.yml@<sha>` lines. |
| OS-08 | `install --driver ui` passes in A/B and mutable on both OSes; the install state file shows a user `scenario` that is an administrator; `session` logs that user in through the greeter, and its fail-before half fails while the greeter shows. |
| ACO-11 | `session` passes on AcornOS with XLibre, lxqt-session, pipewire, wireplumber and the PipeWire socket asserted; a hardware ledger entry for AcornOS on both required machines. |
| OS-17 | The nightly gate runs the recpart, recstrap and recinit CLI suites and the root suites of recpart and recstrap (`loop_disk`, `recstrap.rs:119-298`) through `check privileged`, and the root-owned-file self-check finds nothing. Not on push: see the Review response. |
| OS-30 | `cargo deny check advisories` runs on push and nightly; `host-tools` passes its recupdate checks, each after its fail-before half; the desktop-apps CI builds the Updater. |
| REC-05 | A gate report with the Recipe e2e step passing for the release commit, plus the eight standalone scenarios of `08`; `testing/verification/recipe/<version>.json` committed; the CHANGELOG and the migration doc point to it. Then the release is cut (owner action). |
| REC-10 | `apps-real` passes on A/B and mutable: an install "for everyone" through the real `pkexec` and policy lands in the right root; `pkcheck` says no before and after the run. Real prompt on the hardware checklist. |
| REC-13 | The gate runs the full Recipe e2e with Ginux every night, and a failed night shows in every `cargo xtask check`. Push CI stays build, clippy, fmt and MSRV. |
| REC-27 | `optional-recipes` passes on LevitateOS; hardware checklist lines for codecs and Steam pass; the recipes' "not yet run" sentence is then removed. |
| RAB-15 | `host-tools` passes its recab checks (compare, install-unit, read-only refusals); `other-root` passes its new `verify-installation` tamper step; `init` keeps running in every A/B `install`. |
| RDS-02 | desktop-apps CI is green with all stories passing on Fedora and the Alpine compile. Licence files: `06-repo-licences-and-trademark`. |
| RDS-03 | `apps-real` on A/B finds the known difference through the real two-root compare and lists the LVM, LUKS and btrfs disk; the hardware checklist line for Recdirstat passes. |
| LEV-21 | The website sentence is softened now; restored when the Steam hardware line passes. |

New scenarios: `host-tools`, `session`, `apps-real`, `optional-recipes`, and the `--driver ui` of `install`. New CI: desktop-apps `fedora` and `alpine`. No new test suites.

## Owner decisions

- **D1 Where the nightly gate runs.** Recommended: a systemd user timer on the build machine, in a separate detached worktree `~/Projects/LevitateOS-gate`. Not a GitHub self-hosted runner.
- **D2 How often, and how much machine time.** Recommended: the nightly level every night that `origin/main` moved, both distros, capped at `--max-hours 7` (estimated 5-8 h for both distros with the system part cached; 10-14 h when it rebuilds, so such a night finishes one distro and the next night the other). The release level, uncapped, before every publish and on Saturday night when there were commits that week.
- **D3 Publish refuses without a gate pass.** Recommended: yes, for both OS releases and Recipe releases, with `--allow-missing-hardware "<reason>"` as the override, recorded in the signed manifest.
- **D4 Which hardware, and for which releases.** Recommended: one Intel and one AMD laptop, both OSes on both, for a `full` release (the kernel, the installer or the desktop changed). A `relock` release (security relock, nothing else) needs the VM gate plus the boot-and-login lines on one machine. The gate decides the kind from the diff (part 4). The owner names the two machines (this is `docs/release-readiness.md` decision 11).
- **D6 Advisories on push.** Recommended: yes, `cargo deny check licenses advisories` on push and nightly, with a dated ignore list as the override.
- **D7 Action pins.** Recommended: every `uses:` pinned by SHA with a version comment, enforced by `cargo xtask check` everywhere except `tools/ginux`, updated with `cargo xtask pins actions --update`. No Dependabot.
- **D8 Steam and codecs until hardware passes.** Recommended: keep both recipes, add the "not yet run on real hardware" sentence, soften the website line now. Alternative: hide both from the catalog until a hardware pass.
- **D9 The hardware collector in the images.** Recommended: no. Run it from a copy of the repo. Revisit if it becomes a user bug-report tool.
- **D10 The ledger in the repo.** Recommended: yes, `testing/verification/`, committed by hand with the release (pathspec commit). The gate never commits.
- **D11 desktop-apps CI containers.** Recommended: Fedora 44 (full build and stories against stand-ins, as `check tui` does for the TUIs) and Alpine 3.24 (musl compile only).
- **D12 The polkit rule in `apps-real`.** Recommended: yes, a run-only rule for the user `scenario` and the three apps' actions, placed in `/run/polkit-1/rules.d` where polkit reads it, else in a copied-and-bind-mounted folder, with polkit restarted and `pkcheck` proving the rule on and off. The real password dialog is a hardware checklist line.
- **D13 Where publish finds what the gate checked.** Recommended: reports live in `~/.local/state/levitate-gate/reports/`, and `release publish` publishes the release folder the gate built (in the gate worktree), never a second build. Alternative: run the release level in the checkout that publishes.
- **D14 Test suites on push.** Recommended: no. The existing CLI suites and the root suites run in the nightly gate; push CI stays quick checks, as `ci.yml:3-6` and AGENTS.md say. A failed night shows in every `cargo xtask check`. Choosing yes would mean a CI job that runs `cargo test`, which the 2026-11-11 decision removed.

## Dependencies and size

- **Needs:**
  - `06-repo-licences-and-trademark` for the licence half of RDS-02.
  - `08-standalone-recipe-distribution` for the standalone scenarios behind REC-05 and its release gate (D10 there).
  - `01-per-machine-state` for the Wi-Fi and password lines of the checklist on A/B, and for a polkit rule without a bind mount later.
- **Works with (adds cells to `testing/gate.toml`):** `03-security-update-process` (`update`, and the recab fact on the updated disk), `10-guest-and-login-security` (`guest-session`), `11-live-media-hardening` (`test-release`, `release-media`), `14-ab-rollback-robustness` (its A/B scenarios; its D9 turns the recab fact to "release binary in both roots"), `16-installer-flow-safety` (`install-guards`, the boot-setup page the ui driver drives), `24-recab-contract-and-testing-hooks` (recab into the base, its D5), `02-release-key-and-channel-trust` (provenance next to the `verification` field), `05-durable-pinned-inputs` (its mirror check runs in the same publish preflight).
- **Unblocks:** honest hardware statements on the download pages (LEV-16, ACO-17), and every "never run" item in the audit's section 4.

Rough size, by part:

| Part | Size |
|---|---|
| 1. Pins check and updater, advisories, desktop-apps CI, `host-tools`, `check privileged`, the `other-root` tamper step | M |
| 2. `cargo xtask gate`, matrix with order check, report, timer, time limit | M |
| 3. Story replay over SSH, `install --driver ui` and the resolver filter, `session`, recqemu keys and screenshots, log masking | L |
| 4. Publish check, release kind, override | S |
| 5. Ledger, checklist, collector, `optional-recipes`, recipe and website text | M (plus owner time on two laptops per full release, one per relock) |
| 6. Story build, Updater story, `apps-real` with the layouts disk and the polkit self-check | L |

Overall: **XL**, in six parts that land separately. Part 2 and part 4 first, since they close LEV-17's publish hole. Part 3 next, since OS-08 and ACO-11 are the high findings.

## Review response

- Major: `init_loop` would run `recab init` as root on the host and rewrite the host's firmware variables (`init.rs:66-87`). Accepted. Confirmed in the code. `init_loop` is gone; no host check may reach `point_firmware` (new constraint). `init` stays covered by every A/B `install`; the tamper half moved into `other-root` as a VM step (1e). A firmware-folder seam was rejected as option 9 (RAB-16).
- Major: `sudo -E cargo test` fails under `secure_path` or leaves root-owned files in `target/`; recstrap's root tests were left out. Accepted. `check privileged` builds as the user, runs only the test binaries with `sudo -n` and `TMPDIR` in the run folder, then fails if any root-owned file is left (1c). recstrap's five root cases (`recstrap.rs:119-298`) are included. The step runs in the gate, not in CI (see the unit-test point below).
- Major: `install-ui` runs are invisible to `login` and `session`, because `resolve_install_selected` accepts only `install` runs (`mod.rs:969-996`). Accepted, fix (a). The ui path is now `install --driver ui`, recorded as `driver: "ui"`; `session` and `apps-real` require it through `needs_driver`; the matrix runs each consumer after its producer, and `cargo xtask check` enforces that order. Named in Changes by component.
- Major: publish cannot find a matching report; gate ISOs live in another worktree and will not hash-match a second build. Accepted, path (b). Reports live in `~/.local/state/levitate-gate/reports/` with absolute paths; publish without `--dir` publishes the `release_dir` the gate built and checked; with `--dir` the hash must match a report. No reproducibility is assumed. Retention loss gives a named rerun line. Settled as D13.
- Minor: the two-machine hardware rule conflicts with D4 and blocks security releases. Accepted. Releases have a `kind`; `relock` needs one machine and is allowed only when the diff shows no kernel, installer or desktop change; `--force-kind` and `--allow-missing-hardware` stay as overrides (part 4, D4).
- Minor: the polkit bind mount hides existing rules and polkit may not see it. Accepted. `/run/polkit-1/rules.d` first, else copy the existing rules before the bind mount; restart polkit after placing and after removing; `pkcheck` proves the rule off, on, then off again (part 6, D12).
- Minor: no runtime estimate. Accepted. An estimate from the 2026-11-18 run manifests is in part 2 (5-8 h for both distros cached), with `--max-hours 7`, rotation of the cut distro, and the uncapped release level on Saturday night (D2).
- Minor: the pin rule rejects already-pinned reusable workflows. Accepted. The rule is `owner/repo[/path]@<40 hex>`; `tools/ginux` is excluded as upstream; a note flags submodule pins of shared workflows that are older than the file.
- Minor: `pw-cli` and `loginctl` may be missing; the password can reach logs. Accepted. Checked: no image ships `pw-cli` (neither desktop lock has `pipewire-utils` or `pipewire-tools`), so the PipeWire check is the `pipewire-0` socket. AcornOS ships `loginctl` with elogind (`acorn-apk-lock.rhai:67`). The password is a documented throwaway and is masked in every captured log.
- Uncovered: OS-17 left recstrap's root tests out. Accepted. They are in `check privileged` (1c).
- Brief fact, unit-test ban: the first draft added `cargo test` to `cargo xtask check` and CI, a root CI job, new `tests/` suites for recab and recupdate, and a Recipe `host.rs` test job on push. Accepted as a correction. All of that is removed. New checks are scenarios with fail-before halves (`host-tools`, `session`, `apps-real`, the `other-root` step); the existing CLI suites run only in the local gate. OS-17's and REC-13's "on push" part is therefore met nightly, not per push; D14 states it.
- Brief fact, recab outside `base.tar.zst`: Accepted. Stated under Constraints and Installed 1.0 systems; this design changes no recab code; the gate reports which recab an updated disk carries (`facts.recab_on_updated_disk`), and the update cell fails once `14` D9 lands if the new recab is not in both roots.
