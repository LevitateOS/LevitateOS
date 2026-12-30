# LevitateOS Release & Publishing Checklist

Detailed reference for `.agents/skills/levitate-publish/SKILL.md`. All commands
assume working directory `~/Projects/LevitateOS`.

---

## 1. Publishable `rec*` Repo Checklist

Every `tools/rec*` program repository must satisfy all of the following before
it is considered publishable-ready:

### Repository & Licensing
- Public GitHub repository under `LevitateOS/<name>` with a concise plain-words
  description (`gh repo view LevitateOS/<name>`).
- Registered in `.gitmodules` under `[submodule "tools/<name>"]` tracking `main`
  (or `master`, matching the repo's default branch).
- `LICENSE-MIT` and `LICENSE-APACHE` present at the submodule root (checked by
  `cargo xtask check` submodule licence step).
- Clean working tree, pushed to origin, with signed-off commits
  (`git commit -s` carrying `Signed-off-by: vince <vinch+gitcred@mailbox.org>`).

### Cargo & Runtime Contract
- `Cargo.toml` inherits workspace fields:
  - `edition.workspace = true`, `rust-version.workspace = true`,
    `license.workspace = true`, `authors.workspace = true`.
  - `repository = "https://github.com/LevitateOS/<name>"`.
  - Non-placeholder `description` on the main crate **and** every sub-crate
    (e.g., `pam/Cargo.toml`).
  - No unused dependencies; no build script requiring host-only C headers
    without a musl-safe path (if it has a `build.rs`, verify it is listed in
    `BUILD_SCRIPTS` in `distro/builder/src/recipe/tools.rs`).
- `--version` prints `<name> <version>` matching `Cargo.toml` (required by
  `xtask/src/tasks/release/own_update.rs::says_version`).
- Raise `version` in `Cargo.toml` whenever behavior changes.
- If a release requires a newer version of another core system program, list
  `<program> <version>` lines in `UPDATE-NEEDS` at the repo root. Only
  programs in `own_programs::PROGRAMS` (present on every system) may be named.

### Documentation & Quality
- `README.md` covers: purpose, commands (including `--json` and `--version`),
  explicit states (if any), files/paths and safety model (honest threat model),
  build instructions inside the LevitateOS repo (including musl notes if
  applicable), known limits, and MIT/Apache-2.0 licence links.
- Explicit state machines (if any) documented in `docs/states.md` matching the
  code.
- No unit tests in LevitateOS repos (only `tools/ginux` keeps upstream tests).
- Checks pass with zero warnings:
  - `cargo clippy -p <crate> [--all-targets] -- -D warnings`
  - `cargo check --target x86_64-unknown-linux-musl -p <crate>`
  - For C-linked/PAM crates on musl, confirm `-C target-feature=-crt-static`
    is set in the OS build recipe.

### Packaging & Release Wiring
Choose the right packaging model:
- **System own program** (part of every image, cannot be removed):
  - `<name>.rhai` beside its code (`part_of_system: true` in `ABOUT`, open
    `version: "0.0.0"`, `unfilled/<file>` URL, 64 zeros SHA-256).
  - Registered in `distro/builder/src/own_programs.rs::PROGRAMS`.
- **Recipe group** (installed via `recipes/<name>.rhai`, pinned to a prebuilt):
  - `recipes/<name>.rhai` with 16-hex key slots
    (`<family>-<key16>/<family>-<distro>.tar.gz`) — never non-hex strings like
    `PENDING`, because `xtask/src/tasks/check.rs::stale_parts` slices 16 chars.
  - Prebuilt family in `distro/builder/src/prebuilt.rs` (`Family`),
    `distro/builder/src/cli.rs`, `xtask/src/cli.rs`, and `PREBUILT_PINS` in
    `xtask/src/tasks/check.rs`.
  - Group entry in `xtask/src/tasks/release/own_update.rs::GROUPS` and listed
    in `xtask/src/tasks/release/mod.rs` (`USAGE`) and `docs/release-runbook.md`.
  - Build recipe in `distro/builder/os-recipes/<name>.rhai` (and variant
    `distro.toml` `[desktop] recipes` + `[[desktop.categories]]`).

---

## 2. Prebuilts and Kernels

Prebuilts live in `LevitateOS/prebuilt` (uploaded with the everyday `gh` login).
Families: `tools`, `blood`, `tui`, `desktop-apps`, `display-server`,
`login-screen`, `recsecret`, `core-utilities`.

```sh
# List all prebuilt targets and inspect current keys (read-only, no root)
cargo xtask prebuilt list
cargo xtask prebuilt key <family> <name> [--distro <id>]

# Compile into local cache (needs root, no ISO) and publish to GitHub
cargo xtask prebuilt build <family> <name> [--distro <id>]
cargo xtask prebuilt publish <family> <name> [--distro <id>]

# Standalone Recipe compiler image
cargo xtask prebuilt publish-runtime
```

After publishing a prebuilt, update the pinned 16-hex key and SHA-256 in the
matching `recipes/<name>.rhai` (do not run `recipe index` if a release build
is in progress).

Kernels (long build — only on explicit owner go):

```sh
# Pin version in distro/variants/<distro>/kernel/metadata.rhai first
cargo xtask kernel publish <distro> --upload
```

The kernel build deletes `build/certs/signing_key.pem` after upload.

---

## 3. Single Program and Firefox Updates

Ships an updated program into `channels/<os>/programs/index.json` (signed with
the release key) without building a new OS ISO. Requires an already-published
release that carries the program and an existing `programs/index.json`.

### Own Programs and Groups
Supported names: `recab`, `recagent`, `recboot`, `recguest`, `recipe`, `recmcp`,
`recupdate`, `recab-gui`, `updater-gui`, `firewall`, `login-screen`, `rec-apps`,
`recsecret`, `web-console`.

1. Raise the version in `Cargo.toml` (apps derive version from `tools/gui`
   commit timestamp), commit, and push.
2. For apps and groups (`recab-gui`, `updater-gui`, `rec-apps`, `web-console`,
   `login-screen`, `recsecret`, `firewall`), build and publish the prebuilt
   first (section 2).
3. Publish dependencies named in `UPDATE-NEEDS` first.
4. Dry-run, then publish:
   ```sh
   cargo xtask release app-update <distro> <name> --from-serial <N> [--notes <URL>] --dry-run
   cargo xtask release app-update <distro> <name> --from-serial <N> [--notes <URL>]
   ```
   - If `recipe` carries a different Ginux than release `<N>`, test a recipe
     that runs a program inside Ginux on an installed system of release `<N>`
     with that release's compiler image, then pass `--ginux-tried-on <N>`.
   - A bad update cannot be retracted: ship a newer version instead.

### Firefox
```sh
cargo xtask release app-update <distro> firefox [--package <URL>] --notes <advisory-URL> --dry-run
cargo xtask release app-update <distro> firefox [--package <URL>] --notes <advisory-URL>
```
- LevitateOS uses Fedora's signed build; AcornOS uses `firefox-esr` from Alpine
  community (do not pass `--recipe-from-tree` to an older release that still
  pins `firefox`).
- Test installing the update on the target release before publishing.

### The Three Cases That Refuse `app-update` (Need a System Release)
1. **Case 1 (Distribution):** changes distribution packages, kernel, or computer start.
2. **Case 2 (Part):** adds, removes, or replaces a system part, file under `/etc`,
   service, account, or file beside `/usr/share/levitate/release-keys/`.
3. **Case 3 (Release):** cannot run on the installed release (e.g., different
   Qt/base library versions or an older release lacks the package).

---

## 4. Full OS System Release

Full details: `docs/release-runbook.md`. Summary in exact order:

1. **Version & notes:** bump `release_serial`, `os_version`, `release_notes` in
   `distro/variants/<distro>/distro.toml`; write
   `docs/website/src/releases/<os>-<version>.json`. `os_version` is
   `MAJOR.MINOR.PATCH` (three plain numbers); the full rule and the release
   check `build release` and `release publish` run are in
   `docs/release-runbook.md`, section 1. A fix in one of our own programs is
   not a system release: ship it with `cargo xtask release app-update` and
   leave `os_version` alone.
2. **Base move only:** update `release` and `signing_key` in `distro.toml`.
3. **Relock & mirror check:**
   ```sh
   cargo xtask base lock <distro>
   cargo xtask base groups <distro>
   cargo xtask mirror check --upstream   # fix gaps with: cargo xtask mirror sync
   ```
   **Hold `recipes/index.json` untouched** until step 10.
4. **Kernel** (only if newer kernel in line): `cargo xtask kernel publish <distro> --upload`.
5. **Prebuilts** (base move): `prebuilt build` & `publish` for `display-server`,
   `login-screen`, `recsecret`, `desktop-apps`.
6. **Build release** (clean, committed, pushed tree required):
   ```sh
   cargo xtask build release <distro> --plan
   cargo xtask build release <distro>
   cargo xtask check licences <distro>
   ```
   Never publish a `--no-sources` build.
7. **Scenarios & release gate:**
   ```sh
   cargo xtask test all <distro> --flavour desktop --mode ab
   cargo xtask test all <distro> --flavour desktop --mode mutable
   cargo xtask test update <distro> --mode ab
   cargo xtask test update <distro> --mode mutable
   cargo xtask gate run --level release <distro>
   cargo xtask gate check <distro> --dir <release_dir>
   ```
8. **Site data & publish** (same checkout and same `--dir` for all three):
   ```sh
   cargo xtask release site <distro> --dir <release_dir>
   cargo xtask release publish <distro> --dir <release_dir> [--allow-plain-key] \
     [--allow-missing-hardware "<reason>"] --dry-run
   cargo xtask release publish <distro> --dir <release_dir> [--allow-plain-key] \
     [--allow-missing-hardware "<reason>"]
   ```
   For offline signing, use `--prepare <DIR>` and `--signatures <DIR>`.
9. **Website deploy:** commit & push `docs/website` + superproject pointer, then:
   ```sh
   (cd docs/website && bun run check && bun run deploy)
   ```
10. **Post-publish (exact order):**
    - In `recipes/`, run `recipe index`, commit and push `index.json`, then
      update the superproject pointer.
    - Run `cargo xtask gate run --level published <distro>` (`cold-fetch`).
    - Sync verified assets to `ssh infra` `~/Downloads/<os>-<version>/`.
    - Run `cargo xtask release status all` (confirm all channels & `programs`
      lists are fresh with >= 10 days remaining).

---

## 5. Channel, Key & Trust Maintenance

```sh
# Check expiry, serials, signers, and listed program updates
cargo xtask release status all

# Renew 45-day signatures for channel + programs list before <10 days left
cargo xtask release refresh <os>|all [--prepare DIR | --signatures DIR]

# Local dry rehearsal without touching GitHub
RELEASE_TRY_DIR=/path/to/try-dir cargo xtask release ...

# Replace only the GitHub release body (no rebuild/upload)
cargo xtask release publish <distro> --notes-only --serial <N> [--dir DIR] [--dry-run]

# Source store inspection & upload
cargo xtask release sources <distro> --plan
cargo xtask release sources <distro>
cargo xtask release sources-check <os> <serial>

# Verify trust path against serial 1 and current channel bases
cargo xtask check trust-path <distro> --dir <release_dir>

# Add signature line / rotate key / publish root-signed revocation
cargo xtask release resign <TAG|OS-programs> [--replace NAME [--bridge]]
cargo xtask release revoke --add <NAME> --reason "<text>"
cargo xtask release revoke --publish <FILE>

# Withdraw old ISO/boot assets (e.g. serial 1 after serial 2 is live)
cargo xtask release withdraw <os> <serial> --assets iso,boot --dry-run
cargo xtask release withdraw <os> <serial> --assets iso,boot

# Standalone Recipe (recipe-pm) release
cargo xtask release recipe <version>
```

Signer requirements: `/usr/local/bin/levitate-release-key` must be root-owned
and not writable by anyone else (`--signer PATH` overrides with a warning).
`~/.config/levitate/release.key` requires `--allow-plain-key` until encrypted
to `~/.config/levitate/release-keys/<name>.age`.
