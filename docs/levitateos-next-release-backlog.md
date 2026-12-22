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
