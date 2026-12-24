# LevitateOS next release backlog

Date: 2026-12-21. Source: lessons from the EmberOS 1.2 production release and
hardening pass. Applies to the LevitateOS release after 1.2 serial 4 (the
published preview).

## Already in shared code (verify in the next LevitateOS build)

- Kernel config in `distro/variants/_shared/kconfig`: `CONFIG_MODULE_SIG`,
  `CONFIG_MODULE_SIG_ALL`, `CONFIG_MODULE_SIG_SHA512`, `CONFIG_AUDIT`,
  `CONFIG_SECURITYFS`.
- `recinit`: enforces `module.sig_enforce=1` and `kexec_load_disabled=1` unless
  `module.sig_enforce=0`.
- `recstrap`: adds `audit=1` to fresh installs for every variant.
- `rpm-effects`: PAM `faillock` and `pwquality`, baseline audit rules,
  `/var/run` and `/var/lock` links, and the SSH hardening drop-in named
  `10-hardening.conf` so first-value-wins beats Fedora's `50-redhat.conf`.
- `recipes/firewall.rhai`: the public zone no longer opens TCP 9090.
- `test-installed-boot.sh`: the generic security-baseline checks (audit=1,
  auditd active, PAM lockout/quality, baseline rules, effective `sshd -T`
  values, module signature enforcement, kexec disabled) already run for
  LevitateOS.

## Must do for the next LevitateOS release

### Kernel and boot

- [ ] Rebuild and publish the LevitateOS kernel with the shared kconfig. The
  published 1.2 serial 4 kernel predates the module-signing, audit and
  securityfs config, so the new init and audit hardening would not be active
  until the kernel is rebuilt. Long build: needs explicit go.
- [ ] Confirm fresh installs receive `audit=1`.
- [ ] Decide the desktop boot-hardening policy: `lockdown=integrity` is
  currently added only when `desktop = "none"` (EmberOS). Either keep LevitateOS
  without lockdown and document that, or deliberately opt in.
- [ ] Document in the release notes that updated systems keep their old boot
  options and how to add `audit=1` (and lockdown if chosen) under
  `/boot/loader/entries/`.

### Base packages and default set

- [ ] Add `audit-rules` explicitly to LevitateOS's base package seeds, as
  EmberOS did, so future relocks do not depend on a transitive dependency;
  verify `auditd` is active and the baseline rules are installed.
- [ ] Verify the public firewall zone leaves TCP 9090 closed on a fresh
  LevitateOS install; update docs if needed.
- [ ] Decide whether `backup` (restic) joins LevitateOS's default desktop set,
  as EmberOS did for the default server set. Today LevitateOS documents
  installing it through Recipe.

### Release, gate and tests

- [ ] Build the next LevitateOS release from a clean tree at the tip of origin
  and submodule tips.
- [x] Add `update` cells for LevitateOS to `testing/gate.toml`: both A/B and
  mutable, updating from serial 1 and from the public channel's serial.
  Evidence: `update` cells list `levitate` and `ember`; the scenario takes both
  serials by default. Not run yet.
- [x] Evaluate enabling `shared-esp-foreign-fallback` for LevitateOS. Evidence:
  enabled in `testing/gate.toml`; it installs from the test-install-base ISO
  and the code under test is shared. Not run yet.
- [x] Add `agent-mark` (A/B) as a gate cell for LevitateOS and EmberOS.
  Evidence: the cell is in `testing/gate.toml`. Not run yet.
- [ ] Run the release-level gate, `release site`, publish, and the
  published-level gate (`cold-fetch` in both modes).

### Notes, limits and hardware

- [x] Add `no-revocation` and `no-mac` limits to LevitateOS notes and
  `limits.json`. Evidence: both ids are in `levitateos-1.2.json`, added after
  release on 2026-12-22; the next release's notes must list them too.
- [ ] Include the hardware-unverified limit and, if hardware records are still
  missing, the explicit `--allow-missing-hardware` reason in the signed
  manifest and release notes.
- [ ] Describe the security baseline and post-update boot-options note in the
  release notes.
- [ ] Decide whether the next LevitateOS release stays a preview or becomes a
  production release, and update `docs/support-policy.md` accordingly.
- [ ] Collect real hardware records for `intel-laptop` and `amd-laptop`, or
  record the missing-hardware reason. The VM gate does not verify real laptop
  Wi-Fi, graphics, suspend or audio.

## Shared open owner items (not solved by EmberOS)

- [ ] Root key and revocation list; no-revocation limit remains until then.
- [ ] Secure Boot signing/chain; Secure Boot stays off and UEFI-only for now.
- [ ] SELinux/MAC policy; no-mac limit remains until then.
- [ ] Encrypt the plain release signing key (the signer warned that
  `~/.config/levitate/release.key` is in clear text).

## Release process lessons from EmberOS

- Reconcile origin and submodule tips before starting a gate. A docs push
  during a gate forces a rebuild and a full re-gate because release metadata
  and fingerprints change.
- Do not delete install scenario run directories during a gate; later cells
  such as `recmcp-one-root` reuse them.
- Ensure `.artifacts/sources/index.tsv` is writable by the publishing user;
  gate builds can leave it root-owned.
- Deploy the website from the `master` branch. A detached submodule HEAD
  deploys a Preview instead of Production.
- Run `cargo xtask gate run --level published <distro>` after every publish,
  then verify assets, channel, sources, live site and the `ssh infra` copy.

## Bugs found on an installed LevitateOS 1.2 (2026-12-24)

Found while setting up a 1.2 desktop (two roots) for development. Installed
there: Recipe 0.2.0, the release's recmcp in `/usr/bin`, and a newer recmcp
build in `/var/opt/recmcp` that the agent program is connected to. B1 to B3
were checked against today's source and are still there; B4 and B5 were only
seen on that computer.

- [ ] **B1. `dev-c` cannot be installed, so neither can `dev-rust`, which needs
  it.** `install system:dev-c` for everyone ends with `finishing the system
  tree: target type changed without metadata update: usr/bin/ld`. Nothing is
  written to the root.
  Cause: `configure` in `recipes/dev-c.rhai` calls `put_link(tree,
  "usr/bin/ld", "ld.bfd")` where binutils ships a regular file. `put_link`
  (`tools/recipe/src/helpers/tree.rs`) replaces the file and leaves the
  package's entry in the target metadata as `file`; the check in
  `tools/recipe/src/target.rs` then refuses the symlink.
  Fix: `put_link` updates or drops the entry of the path it replaces, as `put`
  does for the mode. Then try the other recipes that link over a packaged
  file, and install `dev-c` and `dev-rust` for real: no gate cell did.
- [ ] **B2. `put_recipe` fails when the connected recmcp is not the one in
  `/usr/bin`.** `error: unrecognized subcommand 'put-recipe'`.
  Cause: `recipes.put` in `tools/recmcp/src/ops/system.rs` starts
  `tool("recmcp")`, which is `/usr/bin/recmcp`, here an older one without that
  subcommand. Fix: start the running program, `crate::program()`, as `ask` in
  `src/helper.rs` does.
- [ ] **B3. The refusal of the root helper names a command that does not
  help.** After `sudo recmcp allow change`, `system` says the level is `change`
  and every read through the helper fails with `sudo: interactive
  authentication is required. The person can write its rule anew: sudo recmcp
  allow change`. Doing that again changes nothing.
  Cause: the sudo rule names the program that wrote it (`src/grant.rs`), and
  the connected recmcp has another path. Only `sudo
  /var/opt/recmcp/recmcp allow change` works. Fix: this text in
  `src/helper.rs`, and the other texts that name the command, give the full
  path when `crate::program()` is not what `recmcp` finds on the PATH; and
  `system` should not report a level whose rule names another program.
- [ ] **B4. `installed` with `for` `everyone` fails without root.** `recipe
  --system installed --json` ends with `recab status failed ...
  '/boot/loader/loader.conf': Permission denied`, also with the level `change`.
  Recipe needs recab's answer only to say which root is which; the list itself
  should still come, or recmcp should read it through the helper.
- [ ] **B5. `system` cannot read the boot loader and Secure Boot**, also with
  the level `change`: `recboot` gets `Permission denied` under `/boot/EFI`. The
  roots and the firewall are read through the helper; the boot part is not.

Gaps, not bugs: no recipe carries the OpenSSL headers (`openssl-devel`) or the
GTK and WebKitGTK 4.1 headers, which common Rust and Tauri projects need, and
none carries rustup, which projects with a `rust-toolchain.toml` or a wasm
target need.

Workaround in use for B1: a recipe `dev-c-local` with the same pinned gcc
packages and `openssl-devel`, placed with `FILES` instead of `PACKAGES`, so no
metadata entry is in the way. It shares files with `dev-c`: it has to be removed
before `dev-c` is installed there.
