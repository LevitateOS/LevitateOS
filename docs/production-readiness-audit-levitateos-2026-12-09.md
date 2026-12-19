# Production readiness audit: LevitateOS, second pass

Date: 2026-12-09. Scope: LevitateOS as shipped (the Fedora/glibc distribution): image, install and boot, updates and release, the running system and base apps, and public docs. AcornOS and the standalone Recipe are out of scope. Superproject at 9273e2f8. The previous audit is `docs/production-readiness-audit.md` (2026-12-07, five products).

## 1. Answer

**LevitateOS is not production ready today.** It is closer than two days ago. The code is much better. Nothing that was fixed has been run.

What changed since 2026-12-07, in code:

- The read-only `/etc` blocker (LEV-01, B1) is fixed in code. A shared `/etc` overlay with its upper layer on `/var` is mounted in the installed initramfs (`tools/recinit/templates/init_installed.template:15-35,460-554`). It has never run on a booted image.
- The guest polkit ordering is fixed (LEV-02). The rule is now `00-reclogin-guest.rules` (`recipes/login-screen.rhai:119-121`), and reclogind refuses to offer the guest if another rule file sorts first.
- `BOOT_INJECT`, sshd and the serial profile are gone from release media, and a release gate scans each live UKI, initrd and overlay for them (`distro/builder/src/release_media.rs:35-80`). The `video=` token is gone too. The gate has not run on a real release build.
- Guest login is off by default (`tools/reclogin/src/config.rs:41`). The root B wipe path, the missing `Boot####` entry and the ESP fallback overwrite are fixed in code.
- The update chain is rebuilt: signed freshness and expiry, a revocation list, recab guards against overwriting the other root, a release gate that needs a clean gate report, a provenance check, and a public source store (`LevitateOS/sources`, 2 buckets, about 1020 assets).
- The website is live with the new text (verified with `curl`). The limits of 1.0 are on the live download page.

What still stands in the way:

- **No gate report exists.** None of the new boot, update, trust and guest code has run on an image. `~/.local/state/levitate-gate/` does not exist (UPD-01).
- **1.1 is not published**, no process schedules the next release, and 1.0 users are 3 weeks behind Fedora and Firefox (LEV-03).
- **The 1.0 media still on offer have no complete source.** The backfill cannot finish (UPD-03). The public licence page links to two 404 files (DOC-07).
- **Private vulnerability reporting is off** on every repo checked. The API answers `{"enabled":false}` (OS-09, DOC-02).
- **CI is red.** License Check fails on every push since 2026-12-07, and `check tui` fails on code pushes (UPD-02).
- **The website went live ahead of its own gate**, with two unverified 1.0 remedies (DOC-14).
- Hardware reach is unchanged: no microcode, no disk encryption, no Secure Boot, no swap, 13 locales.

There are no new blockers. The three old blockers are now: B1 fixed in code, never run; B4 (signing key) partly done; B5 (GPL source) partly done, open for 1.0 only.

Owner stage-0 steps (offline key backup, scoped token, security mailbox, trademark search, licensing review, test laptops) and the decision to sign 1.1 with the current `2026-11` key, with the encrypted signer afterwards, are not findings and are not counted here.

### Counts

New findings, after merging duplicates and applying the verifiers' corrected severities:

| Area | Blocker | High | Medium | Low | Info | Total |
|---|---|---|---|---|---|---|
| Image and base (IMG) | 0 | 0 | 1 | 7 | 0 | 8 |
| Install and boot (INS) | 0 | 0 | 1 | 6 | 1 | 8 |
| Update and release (UPD) | 0 | 2 | 3 | 6 | 2 | 13 |
| Running system and apps (DSK) | 0 | 0 | 2 | 4 | 1 | 7 |
| Public docs (DOC) | 0 | 0 | 6 | 7 | 0 | 13 |
| **Total** | **0** | **2** | **13** | **30** | **4** | **49** |

Two findings were refuted (INS-01, DOC-13, see the appendix). DSK-01 is merged into UPD-01, and MISSED-IMG-02 into UPD-07. They are counted once.

Prior findings re-checked (98 distinct issues, aliases such as `LEV-01 / OS-23 / RAB-01` counted once; rows that list several IDs with commas count each ID):

| Status | Count | Note |
|---|---|---|
| Fixed | 42 | 20 of them are fixed in code only and have never run on a booted image |
| Partly fixed | 18 | |
| Open | 38 | |
| Regressed | 0 | |

## 2. What stands in the way of 1.1 and production

### G1. None of the new boot, update, trust and guest code has run (UPD-01, DSK-01; high)

- **What is wrong:** The 2026-12-07 waves rewrote the update chain, added the `/etc` overlay, the guest rule check and recab in the base. The scenarios that prove them have no run record: `machine-state`, `settings-fallback`, `machine-state-update`, `machine-state-1.0`, `guest-session`, `other-root-guard`, `ab-*`, `update`, `update-bridge`, `channel-trust`. Verified status: this is a release gate, not a code defect. The code already enforces it.
- **Evidence:** At 2026-12-09 16:18-16:21 CET, `~/.local/state/levitate-gate/` does not exist (no report, no `last.json`). `.artifacts/out/*/scenarios/` hold only `release-media` (`A2H1Bw8w3CwlifWE`). Older logs are from 2026-11-18 or earlier and predate topic 01. A `release` build (pid 380087, started 14:59Z, "writing the rootfs image") and an acorn test-install-base build were still running. `docs/production-readiness-designs/README.md:17`: "Nothing has run in a VM yet". `testing/gate.toml:45-63`. `publish.rs:176-186` calls `gate::publish_check`, which refuses without a clean release-level report. The only bypass, `--allow-missing-hardware "<reason>"`, is recorded in the signed manifest (`gate.rs:1766-1778`).
- **Impact:** The biggest change is about 400 lines of busybox shell in `init_installed.template` that mounts an overlay on `/etc` at every boot of every A/B system. A mistake gives the `locked` fallback on every machine, or a boot failure. The 1.0-to-1.1 hop runs the already-shipped 1.0 `recupdate` and `recab` against 1.1 content, and was only run by hand on 2026-11-18 against an older test 1.1. A refusing 1.0 client cannot be fixed except by hand. The build already refuses an initramfs whose busybox lacks a needed applet (`tools/recinit/src/install.rs:62-90,114-125`), which narrows one risk.
- **Two limits on what the gate proves:** `gate.toml:61-63` leaves out `late-update-from-1.0`, `machine-state-1.0` and the other scenarios that start from published 1.0. In `update.rs:43-44` the guest trusts a throwaway key, so the production-key path is covered only by the offline trust-path check.
- **Fix:** One release-level gate run on the exact 1.1 candidate, in A/B and mutable mode on this OS: `update` from the published serial-1 ISO, `update-bridge`, `ab-*`, `machine-state*`, `settings-fallback`, `guest-session`. Keep `machine-state-1.0` (the 1.0-to-1.1 hop) as a publish input. Record the manifests.

### G2. The 1.0 media still offered have no complete source (UPD-03; high; also LEV-15, B5)

- **What is wrong:** The mirror and the publish gate fix 1.1 onward. The two 1.0 releases that people can download today are not covered. The published `SOURCES.txt` of levitateos-1 has 711 lines, 697 `unknown` hashes, 694 Fedora SRPM lines. The release body is only "Release levitateos-1". The backfill refuses: the Levitate firefox 160.0-1.fc45 SRPM is gone from Koji, and the 1.0 `base.tar.zst` lacks the runtime OCI images. The store holds `fedora45--firefox-161.0-1.fc45.src.rpm` under `bucket-levitateos-1` with label `levitateos-1`, not the Firefox 160 that 1.0 shipped. Cause: `release_serial` is still 1 (`distro.toml:16`), so later builds are labelled as 1.0.
- **Verifier corrections:** The firefox SRPM that blocks the backfill is MPL-2.0, not GPL. The legal exposure is the GPL SRPMs that are unrecorded or may vanish from Koji, which `unknown` hashes cannot prove. Busybox: the 1.0 initramfs binary is busybox.net's prebuilt 1.35.0; the store holds 1.37.0 source. The 1.35.0 source exists at busybox.net, so the gap is that the project neither mirrors it nor names its build configuration. The gap between 694 SRPM lines and 692 store assets was not resolved.
- **Evidence:** `curl -sL .../levitateos-1/SOURCES.txt`; `gh release view levitateos-1 -R LevitateOS/releases --json body`; `LevitateOS/sources` `index.tsv` (1011 lines, 692 `fedora45--`); `/home/vince/.claude/plans/prod-ready/carry-over.md:277-285`; `distro.toml:16`.
- **Impact:** Until 1.1 is the channel and the 1.0 ISOs are withdrawn, the B5 exposure persists for 1.0: a written offer, links to third-party servers, one GPL binary without its own mirrored source. The withdraw tool (`xtask/.../withdraw.rs`) works only after 1.1 is the channel.
- **Fix:** Decide now: publish 1.1 and withdraw the 1.0 ISOs promptly (keep `release.json`, base, parts). Run the backfill with an explicit, published statement of the gaps that cannot be recovered. Set `release_serial` before any more source upload. Mirror busybox 1.35.0 source and record its configuration.

### G3. No security-update cadence, 1.1 not published (LEV-03; high; partly fixed)

- **Status:** The lock is current: `levitate-rpm-lock.rhai:8` `locked_on() "2026-12-07"`, `recipes/firefox.pins` firefox 161.0-1.fc45, kernel 7.3.4 (`kernel/metadata.rhai:15-17`). 1.1 is unpublished (`distro.toml:12,16` still `os_version = "1.0"`, `release_serial = 1`). The only `schedule:` is the mirror (`.github/workflows/mirror.yml:12-13`). Topic 03 phases 2-3 (support policy, date guards, security watch, `release prepare`) are "not started" (`docs/production-readiness-designs/README.md:27`). `gh release list -R LevitateOS/releases` shows only `levitateos-1` and `acornos-1` (2026-11-18).
- **Impact:** The owner can ship a patched 1.1 once the gate allows it, but nothing schedules the next one. Firefox's own updater is off (`recipes/firefox.rhai:73`), and the browser changes only with a signed release (IMG-01).
- **Fix:** Publish 1.1, then add the relock schedule, an advisory watch and a numeric target for Firefox and kernel releases. It stays high until 1.1 ships and a recurring process exists.

### G4. Hardware and platform gaps that were open and still are (LEV-05, LEV-06, LEV-07; high; open)

| ID | Verified status today | Evidence |
|---|---|---|
| LEV-05 / OS-24 No CPU microcode | open. The built rootfs has no `usr/lib/firmware/amd-ucode` or `intel-ucode`. Topic 18 not started. Disclosed as limit `no-microcode`, and shown on the live download page. | `distro/variants/levitate/distro.toml:176-178`; no ucode in `levitate-rpm-lock.rhai`; only a filter at `distro/builder/src/compose.rs:927-931` |
| LEV-06 / OS-06 No disk encryption | open. Topic 13 not started. Disclosed as `no-encryption`. | `tools/recpart/src/policy.rs` offers vfat/ext4/swap only; only `cryptsetup-libs` locked; kernel `DM_CRYPT=y` is ready |
| LEV-07 / OS-05 UEFI only, no Secure Boot | open. Topic 12 phase 2 not started. Phase 1 (boot entry, ESP safety) landed. Disclosed as `uefi-only`. | `distro.toml:116` `systemd-boot-unsigned`; `_shared/kconfig:609` `LOCK_DOWN_KERNEL_FORCE_NONE=y`; `recboot/src/main.rs:120,231-234` prints the state only; `reciso` UEFI only |

Impact and fix are unchanged from the 2026-12-07 audit section 3.1 (LEV-05 to LEV-07): ucode plus an early cpio in recinit and recuki, LUKS2 in recpart and recinit, signed shim and UKI with lockdown.

### G5. CI is red and gates everything (UPD-02; medium, listed here because it blocks the release gate)

- `License Check` (cargo-deny `licenses advisories`) failed on all 72 runs from 2026-12-07T09:02Z to 2026-12-09T14:43Z. The last success was 2026-12-07T05:23Z. At HEAD, run 48327354567 says "advisories FAILED, licenses ok". `deny.toml:42` has `ignore = []`.
- The `CI` workflow passes on doc-only pushes and fails on code pushes (9273e2f8, 1da2209f, b9f03633). Run 48327354672, step `cargo xtask check tui`: `[FAIL] snapshots install-docs on acorn/levitate: 6 snapshot(s) differ`.
- The release gate runs the same `deny` command (`xtask/src/tasks/gate.rs:1005-1008`), so the 1.1 candidate fails that cell until this is fixed.

### G6. The website went live ahead of its own gate (DOC-14; medium)

The carry-over says "Deploy only after the 1.0 backfill and the workaround scenarios pass" (`carry-over.md:416`), and the designs README row 25 says the deploy waits for the publish. The live site already serves website 64c480c. Two untested 1.0 remedies (`dead-pin-workaround`, `late-update-remedy`) are public, `/blog` is proxied, and the licence page links to missing assets. See DOC-14, DOC-05, DOC-07.

### Other prior highs still open or partly fixed

| ID | Status | One line |
|---|---|---|
| OS-09 private vulnerability reporting | partly | `gh api repos/LevitateOS/<r>/private-vulnerability-reporting` returns `{"enabled":false}` on all 21 repos checked. `SECURITY.md:11-13` offers `security@levitateos.org`. Live `releases` SECURITY.md is still the old PVR-only text. The publish gate (`publish.rs:985-1040`) will stop 1.1 until PVR is on or `--no-security-contact-check REASON` is given. See DOC-02. |
| OS-14 Updater never run | open | `tools/gui/updater/README.md:84` "Not run: the app was never started". |
| OS-08 tests drive apps and login | partly | Code exists (`install.rs:263-266`, `desktop_session.rs`), no run record. |
| OS-12 mutable update power cut | partly | Docs say to rerun `recupdate apply` (`apply.rs:13-14,240-307`). No staging, no live-ISO recovery text. The two areas disagreed (open vs partly) and no verifier settled it. |
| X-01 support period | open | No `docs/support-policy.md`, no `SUPPORT_END`. See DOC-01. |
| REC-09 / RDS-01 Stop cannot stop pkexec run | open | `tools/gui/kit/run.cpp:68-71,47-49`. After auth pkexec runs the target as uid 0, so the user's signal is refused. |
| RDS-03, REC-10 GUIs never run on real recab/polkit | open | RDS-03 now fails for certain (DSK-02). `gate.toml` `apps-real` cells are commented out. |

The signing key (LEV-04, OS-01, B4) is `partly fixed`. The signer (`tools/release-key`, age scrypt, non-dumpable) and runbook exist. The owner's plan is to sign 1.1 with `2026-11` and encrypt afterwards. The one technical gap that remains is UPD-04: the 1.1 base ships no root key, so revocation is inert.

## 3. Prior findings re-checked

Statuses are the verifiers' where they disagreed with an auditor. "Fixed (code)" means the code does what the finding asked and nothing has run it on a booted image or in the gate. Old severity is from the 2026-12-07 audit; where an alias list has two severities, both are shown.

| Prior ID | Old | Status today | Evidence | Note |
|---|---|---|---|---|
| LEV-01 / OS-23 / RAB-01 `/etc` read-only on A/B | blocker / medium | fixed (code), never run | `init_installed.template:15-35,460-554`; `recinit/src/installed.rs:61-62`; `recab/src/booted.rs:1-12`; kernel `CONFIG_OVERLAY_FS=y` | Two verifiers: fixed (code). The image verifier says partly (not run). Judgement: fixed (code). Mixed 1.0/1.1 roots still need a release-note line (DSK-05) |
| LEV-02 guest polkit order | high | fixed (code), never run | `recipes/login-screen.rhai:119-121`; `reclogind/guest.rs:412-430`; `dist/guest/00-reclogin-guest.rules` returns NO for non-listed actions | Rule sorts before `50-*`, `empower`, NetworkManager rules |
| LEV-03 no security-update cadence | high | partly | see G3 | |
| LEV-04 / OS-01 signing key | high / blocker | partly | `tools/release-key/src/main.rs:116-122`; `signer.rs:36-132`; `distro/keys/release/` holds `2026-11.pub` only | Signer built, owner plan as above. UPD-04 remains |
| LEV-05 / OS-24 microcode | high / medium | open | G4 | |
| LEV-06 / OS-06 encryption | high | open | G4 | |
| LEV-07 / OS-05 Secure Boot, UEFI only | high | open | G4 | |
| LEV-08 / OS-26 / RAB-09 `recab update` overwrites other root | medium | fixed (code), never run | `update.rs:628-669`; `ab.rs:239`; `other_record.rs:333-374`, `--discard-changes` | Gaps: MISSED-UPD-01 (UPD-11), a 1.0 machine has no record so no guard, unmountable other root has no guard |
| LEV-09 / OS-10 channel expiry and freshness | medium / high | partly | `trust.rs:566-656` issued/expires, 45 days (`xtask/.../mod.rs:58-59`); warning only | Reminder workflow not deployed (UPD-07). Revocation inert without root key (UPD-04). No cap on serial jumps |
| LEV-10 / OS-25 guest default | medium | fixed (code), never run | `config.rs:41`; `dist/reclogin.conf:22-30`; `recsetup/request.rs:35-39` | 1.0 images keep guest on; limit `guest-on` published |
| LEV-11 SELinux no policy, module sig not enforced | medium | open | Built config: `SECURITY_SELINUX=y`, no `MODULE_SIG_FORCE`, `LOCK_DOWN_KERNEL_FORCE_NONE=y`; only `libselinux` locked (`levitate-rpm-lock.rhai:130`) | Module key is an ephemeral build-tree key; enforcement needs a persistent-key plan |
| LEV-12 / OS-19 no swap or zram | medium | open | `recpart/src/plan.rs:52` | Limit `no-swap` |
| LEV-13 13 locales | medium | open | `distro.toml:159-171` | Limit `locales-13` |
| LEV-14 / OS-18 A/B roots 20 GiB fixed | medium | open | `recpart/src/policy.rs:110-115` | |
| LEV-15 / OS-02 GPL source (B5) | medium / blocker | partly | G2; gate at `publish.rs:136,231-242` | Fixed for 1.1 onward in code, open for 1.0 |
| LEV-16 release notes omit limits | medium | fixed (live) | `levitateos-1.0.json` limits; live `/releases/levitateos/1.0/` and download page list them | GitHub release body still the stub (IMG-08) |
| LEV-17 CI never builds; unpinned actions | medium | partly | Every `uses:` is a 40-hex SHA except local `ci.yml:24`, enforced by `xtask/src/tasks/pins.rs`; local gate timers `gate.rs:2272-2347` | Products run local by policy. One unpinned `actions/checkout@v4` in `docs/releases-repo/.github/workflows/channel-expiry.yml:19` |
| LEV-18 / OS-15 / OS-34 test hooks and sshd on release media | low / medium | fixed (code), gate never run on a real release build | `live-overlay.rhai:46-48`; `release_media.rs:35-90`; `release.rs:210-228`; `publish.rs:206-230` | 1.0 ISOs keep the hook; limit `live-test-hook` |
| LEV-19 forced `video=` | low | fixed | `release.rs:65-73`; gate `release_media.rs:58-60` | |
| LEV-20 privacy page omits daily check | low | fixed (live) | `PrivacyPage.astro:44-47`; `recupdate/src/release.rs:25-83` | |
| LEV-21 Steam claim | low | partly | `RecipePage.astro:350` hedged; rendered strength `variants.ts:92` "Full glibc and 32-bit compatibility" is on the live home page; `variants.ts:84` is a `description` field no component renders | `lib32` is not in the default set and has never run |
| OS-03 slot B wipe | high | fixed (code), never run | `recab/src/slot_b.rs:40-133`; `recpart/src/slot.rs:135-166`; `installation.rs:205-257` | `--slot-b-erase PARTUUID` skips checks by design |
| OS-04 / RAB-03 no `Boot####` entry | high | fixed (code), real firmware untested | `recab/src/init.rs:111-145`; `recboot/src/firmware.rs:226-325` | INS-06 |
| OS-07 boot step has no app | high | fixed | `distro/contract/src/install_ux.rs:28`; `tools/tui/apps/install/boot-setup` | |
| OS-08 tests never drive apps/login | high | partly | see section 2 | |
| OS-09 PVR off, security contact | high | partly | see section 2 | |
| OS-12 mutable update power cut | high | partly | see section 2 | Areas disagreed |
| OS-14 Updater never run | high | open | see section 2 | |
| OS-16 ESP fallback overwritten | medium | fixed (code), never run | `recboot/src/loader.rs:236-278`; `recab/src/init.rs:83-104` | INS-08 |
| OS-17 CI runs no tests for update/install tools | medium | partly | Policy is no unit tests; scenarios exist but the gate has not run; `tools/recab/tests/slot_b_guard.rs` is the only test file | Install-boot said open, update-release said partly. Judgement: partly |
| OS-22 mutable `/boot` not checked as ESP | medium | fixed (code), never run | `recboot/src/esp.rs:73-131`; `recab/src/init.rs:62` | |
| OS-30 CI checks licences not advisories | medium | partly | `license-check.yml:18-20`, `deny.toml:30-42` run advisories, and fail (UPD-02) | No Updater/desktop-apps CMake CI |
| OS-32 ESP world-readable | low | fixed (code), never run | `recpart/src/exec.rs:351-358`; `recstrap/src/fstab.rs:458-471`; `recab/src/fstab.rs:40-51` | New installs get `umask=0077` |
| OS-38 `link_stays_inside` lexical | low | partly | `parts.rs:240-258,331-336` refuse symlink components, `O_NOFOLLOW` | Effectively contained |
| OS-41 / REC-38 pkexec by relative name | low | open (low) | `tools/gui/*/src/client.cpp`, `disk/src/window.cpp:34-35` | See DSK-04. The verifier kept it at low |
| OS-43 release docs stale, GitHub body bare | low | partly | `release-engineering.md:3-6` correct; `README.md:145-209` stale (DOC-03); body still "Release levitateos-1" | |
| OS-21, OS-33, OS-35 | medium / low / low | fixed | `progress.rs:1-22`; `preflight.rs:457-476`; `recuki/src/lib.rs:122-154` | Interrupted step, loop devices, EFI stub from rootfs |
| OS-27, OS-28, OS-29 publish resume, signature check, provenance | medium | fixed (code), never run | `publish.rs:94-128,257-273,327-357,452-499,543-580` | Caveats: untracked files (UPD-12), `--allow-unpushed` not recorded (UPD-13) |
| OS-20, OS-31, OS-36 | medium / medium / low | open | No install-time hash check against `release-set.json`; no statvfs in `recupdate`; no screen reader on live media | OS-20, OS-31 and OS-36 were not re-read in depth by the install verifier |
| OS-37, OS-39, OS-42 | low | open | `parts.rs:173-198`; `check.rs:14-22,212-228`; `recupdate-notice.service` bare `ExecStart` | |
| RAB-02, RAB-05, RAB-07, RAB-08, RAB-10 | high / medium | fixed (code), never run | `installation.rs:276-287`, `proven.rs:176,342-367`, `recab_lock.rs:30,55`, `recboot/src/loader.rs:323-420` | Trial option, proven-boot rule, other-root health, shared lock, ESP loader refresh |
| RAB-11, RAB-13 | low | fixed (code), never run | `ab.rs:747-770`, `ab.rs:333-360` | |
| RAB-12, RAB-14, RAB-16, RAB-17 | low | fixed | REQ-7 (`REQUIREMENTS.md:163`); `ab.rs:518-547`; `xtask/src/tasks/check.rs:30-35`; `update.schema.json` | Two auditor citations were wrong (RAB-12, RAB-14); status holds |
| RAB-06, RAB-15, RAB-19 | medium / low | partly | `ab.rs:691-745` (promotion at systemd `running`, INS-03); one test file; `gui/recab/src/status.cpp:9-14` `!= 12` | Recab and its app ship together, skew needs a hand-made mix |
| RAB-18 close during copy/update | low | open | No `closeEvent` in `gui/recab`, `gui/updater` | |
| RAB-04 / REC-11 / RDS-02 licence half | high | fixed | `tools/gui/LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`; `recipes/LICENSE-*` | |
| RDS-02 CI half | high | open | `tools/gui/.github` does not exist | |
| REC-09 / RDS-01 | high | open | see section 2 | |
| RDS-03 never run against real recab | high | open | DSK-02 | Would fail today |
| RDS-04, RDS-06, RDS-07, RDS-09, RDS-13, RDS-15 | medium / low | open | `mess.cpp:143-146`; `CMakeLists.txt:5`, `rec-apps.rhai:21-27`; `scan.cpp` no timeout; `pages.cpp:415-435`; `window.cpp:470-475`; `rules.cpp:18-29` | |
| RDS-05 stale comparison | medium | partly | `window.cpp:494-499` | Key coverage of the other root not checked |
| RDS-14 non-atomic write | low | fixed | `rules.cpp:33-37` `QSaveFile` | |
| REC-06, REC-15, REC-16 | high / medium | fixed (code), never run | `ginux-oci/src/prepare.rs:7-19,162-195`; `recipe/src/system.rs` receipt migrations; `system/journal.rs` | REC-06 keeps a shell fallback with a notice when `ginux-image` is missing |
| REC-10 GUI flows never ran on real recipe/polkit | high | open | `gate.toml` `apps-real` commented out | |
| REC-23, REC-25, REC-26, REC-27, REC-37 | medium / low | open | `gui/recipe/src/client.cpp:516-523`; 10 `setAccessibleName` calls, no `QTranslator`; `steam.rhai:67`; limit `codecs-unrun`; no timer in `Run` | REC-26 NVIDIA and REC-27 are stated honestly as limits |
| REC-28 profile.sh shadowing | low | partly | `profile.sh:1-15`, `packages.rs:134` | Warns, user bin still first on PATH |
| REC-41 Firefox hard-coded bookmark | low | fixed | `recipes/firefox.rhai:76-80` | |
| X-01 support period, EOL | high | open | `SECURITY.md:5`; no `docs/support-policy.md`; no `SUPPORT_END` | DOC-01. The image auditor said partly; the docs and update verifiers say open |
| X-02, X-05, X-09 backup, input method, TRIM | medium / low | open | topic 27 not started; no fcitx/ibus daemon (`plasma.pins:35` has `ibus-libs` only); no `fstrim.timer` in the built rootfs | |
| X-03 / X-04 login a11y, translations | medium | open | no speech or catalogs in `tools/reclogin/src`; no `QTranslator` | |
| X-06 fwupd | medium | open | `plasma.pins` has pulled `fwupd` since 2026-11-16 (`60d3ad4`); `firmware-updates.rhai:22-23,39-40` is musl only; no front end | The auditor's "partly" was wrong; verifier: open |
| X-07 printing drivers | medium | open | `printing.rhai:41` has `ipp-usb` since 2026-11-15/16; no gutenprint, foomatic, hplip | The `ipp-usb` gap was AcornOS-only; verifier: open |
| X-08 docs contradict notes | medium | fixed (live) | `08-updating.ts`, `pages.ts:25-30`; live `/docs/updating/` | |
| X-10 trademark | low | fixed | `TRADEMARKS.md`; `distro.toml:221-224` excludes; no `fedora-*` in any lock | Docs verifier overruled the auditor's "partly" (see DOC-13) |
| ACO-17, ACO-19, ACO-20 website and os-release items | low | fixed | `HomePage.astro:159` (live); `Footer.astro:16-19`; `distro.toml:18-20`, `schema.rs:30-41` | ACO-20 fields ship with 1.1; `SUPPORT_END` still absent |

## 4. New findings by area

Verified is the adversarial verifier's result: **confirmed**, **partly** (the text and severity here are the corrected ones), or **found by verifier**.

### 4.1 Image and base (IMG)

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| IMG-02 | medium | Kernel line is non-LTS `latest` (7.3.4) with no end-of-life or age guard. The bundle is built on the owner's machine and unsigned | EOL guard, consider LTS, signed `SHA256SUMS`, properly named repo | confirmed |
| IMG-01 | low | Privacy page says "Recipe updates Firefox"; nothing updates Firefox between full releases. The page is not false, the stale browser is LEV-03 | Reword to "updated with each LevitateOS release" | partly (was medium) |
| IMG-03 | low | Thin kernel hardening: `KEXEC=y`, `DEBUG_FS_ALLOW_ALL=y`, no `INTEL_IOMMU_DEFAULT_ON`, no `init_on_free` | Fold into topic 19 | confirmed |
| IMG-04 | low | CUPS and Avahi start on every desktop; public zone allows `mdns` | Start Avahi on printer add; drop `mdns` from public | confirmed |
| IMG-05 | low | English-only spell check with 13 locales, no input method | Install the dictionary of the chosen locale | confirmed |
| IMG-06 | low | `etc/chrony.conf:8` is `pool 2.fedora.pool.ntp.org iburst`, nothing rewrites it | Request a vendor zone or use `pool.ntp.org`; update privacy page | partly (now verified) |
| IMG-07 | low | `designs/README.md:28` says "sources repo is not created yet"; it exists | Update row 04 | confirmed |
| IMG-08 | low | GitHub release body of `levitateos-1` is "Release levitateos-1": no limits, no notes link. Same stub the docs verifier named for 1.0 | Put limits or the notes URL in the body (`--notes-file`, `publish.rs:139`) | found by verifier (MISSED-IMG-01) |
| IMG-09 | low | Channel-expiry reminder not deployed | merged into UPD-07 | found by verifier (MISSED-IMG-02) |

Details:

- **IMG-02.** Evidence: `distro.toml:37`; `kernel/metadata.rhai:15-17`; `pipeline/kernel.rs:334-368` checks kconfig options only; `linux-prebuilt.rhai:20-31,38-47`. Verifier correction: the mutable tag `0.0.0-pre-alpha` in `LevitateOS/leviso` is not an integrity hole. The asset is fetched with a pinned sha256 (`linux-prebuilt.rhai:25,75,79`) and a `SHA256SUMS` asset exists. The gaps are support-state tracking and provenance. Impact: kernel CVE exposure depends on someone remembering to rebump, and short-lived stable branches lose fixes a few weeks after the next mainline release.

### 4.2 Install and boot (INS)

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| INS-02 | medium | Installed loader has `editor 0` and only "normal" and "shipped settings" entries per root. No safe-graphics entry anywhere | Add a `nomodeset` entry per root, or keep the editor on | confirmed |
| INS-03 | low | A trial root becomes default as soon as systemd says "running" (`ab.rs:686-745`); a session with an unusable screen is promoted | State it in the notes; optionally delay promotion | confirmed |
| INS-04 | low | Duplicate PARTUUID (cloned disk) stops the default root with a message that names no device (`init_installed.template:111-116`) | Name the devices, say "detach the cloned disk" | confirmed |
| INS-05 | info | `limits.json` has `fixed_in: null`. Nothing reads `fixed_in`; the notes file's `limits` list decides. `levitateos-1.1.json` must leave out `etc-readonly-ab`, `guest-on`, `update-manual-once` | Publish-step note | partly (was low) |
| INS-06 | low | New `Boot####` number is chosen from decodable entries only; a non-decoding vendor entry could be overwritten (`firmware.rs:200-209,269,285-294`) | Compute `used` from `efi.names(GLOBAL_GUID)` | confirmed |
| INS-07 | low | No ESP free-space check before `recab update` or `copy` write boot files (`boot.rs:411-430`, `update.rs:693-697`) | Check 2x kernel and initramfs first | confirmed |
| INS-08 | low | `recab init` deletes a Fedora systemd-boot on a shared ESP when its SHA-256 is in `shipped-loaders` (`loader.rs:186-195,291-318`). Fedora's `Boot####` entry is then left dangling; Fedora stays reachable through the shared menu | Count the legacy path as ours only with recab 1.0's own layout | found by verifier (MISSED-INS-01) |
| INS-09 | low | `recab copy` and `update` run `mkfs.ext4 -F` on the other root when it does not mount as ext4 (`ab.rs:336-341`, `other.rs:111-121`), with no content check. A user who reformatted root B in place loses it | Refuse on a non-ext4 signature and point to `--fresh` | found by verifier (MISSED-INS-02) |

Detail, INS-02: `loader_with_default(None, ...)` writes `timeout 5` and `editor 0` (`entry.rs:316-330`). The A/B entries are at `entry.rs:63-74`. No entry has `nomodeset` (grep over distro and tools: none). The live ISO loader has the editor on (`reciso/src/lib.rs:309-314`). `release.rs:60-65` tells users to add `video=...` "in the boot menu's editor", which the installed loader disables. Impact: a laptop whose GPU shows a black screen cannot be rescued from the boot menu. The user must boot the live ISO and chroot. The limits `vm-only` and `nouveau-only` already say real-hardware GPU support is untested.

### 4.3 Update and release (UPD)

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| UPD-01 | high | No gate report; new update, trust, overlay and guest code never run (also DSK-01). Release-gate item, not a code defect | One release-level gate run on the 1.1 candidate (G1) | partly (high as a gate item); DSK-01 confirmed |
| UPD-03 | high | 1.0 media on offer have no complete source (G2, B5) | Publish 1.1, withdraw 1.0, state the gaps | partly (high, unchanged) |
| UPD-02 | medium | CI red: License Check on all 72 runs since 2026-12-07; `check tui` fails on code pushes | Bump crates, dated `ignore` where unreachable, fix snapshots | partly (core holds) |
| UPD-04 | medium | The 1.1 base ships no root key and no revocation list, so revocation is inert on every 1.0 and 1.1 system | Ship `2026-12.root.pub` in the 1.1 base | partly (corrected) |
| UPD-06 | medium | Channel repo can be rewritten by the everyday GitHub login (admin, no branch protection) | Protect `main`; publish from a separate account or the scoped token | confirmed |
| UPD-05 | low | Documented token scope does not fit `release publish` (it also writes to `LevitateOS/sources` and pushes a tag) | Scope the token to releases and sources; give the tag push the same token | confirmed |
| UPD-07 | low | Nothing reminds about channel expiry; the workflow is not in `LevitateOS/releases`; no gate cell; live 1.0 channel has no `expires` (also IMG-09) | Install the pinned workflow; add a gate or timer cell | partly (was medium) |
| UPD-08 | low | Revocation list and release manifest share one key and one parser without domain separation (`trust.rs:158-166,291-312,386-409`) | Add a `kind` field or `deny_unknown_fields` | confirmed |
| UPD-09 | low | A 404 for `revoked.json` counts as "no list" on a machine that never saw one (`trust.rs:420-427`). Unused today: no base carries a root key | Treat 404 as "no list" only without a root key; enforce root key and list shipping together | confirmed (conditional) |
| UPD-10 | info | Ten `RECUPDATE_*` variables in the root binary. No unprivileged route: pkexec, the Recab GUI and the services use clean environments | Defence in depth: allowlist check or test-only seams | partly (was low) |
| UPD-11 | low | `recab update` can overwrite the other root with the release already installed: `check` and `fetch` are two independent downloads and the fetched serial is never compared (`update.rs:629-641,678`; `release.rs:257`; `release_route.rs:293-304`; `apply.rs:426-447`) | Refuse when `fetched.serial != wanted.serial` before step 2 | found by verifier (MISSED-UPD-01) |
| UPD-12 | low | Untracked files bypass the dirty check and "committed keys": an untracked `.pub` in `distro/keys/release/` enters the 1.1 trust set and publishes with `dirty: false` (`update_release.rs:130,149`; `tools.rs:1063-1070`; `keys.rs:64-77`) | Read keys from `git ls-files`; count untracked build inputs as dirty | found by verifier (MISSED-UPD-02) |
| UPD-13 | info | `--allow-unpushed` leaves no trace in the signed manifest (`publish.rs:489-497`) | Record `source.unpushed` | found by verifier (MISSED-UPD-03) |

Details, medium and above (the highs are in section 2):

- **UPD-02.** Full advisory list per verifier: quick-xml 0.37.5 (RUSTSEC-2026-0194/0195, xtask); zip 2.6.1 (0367/0368/0369/0429/0545/0548; levitate-recipe, distro-builder); url 2.5.8 (0592, via ureq in recupdate and recipe); curve25519-dalek 4.1.3 (0620, not x25519-dalek; reaches release-key via ed25519-dalek and age; affects only nightly builds on the AVX-512 backend, so a candidate for a dated ignore); serde_json 1.0.154 (0649/0650/0659; a direct dependency of recupdate, recab, recipe, recboot, recpart; 0650 is "Parsing Value from untrusted input can overflow stack"). recupdate parses signed channel bytes into typed structs after the signature check (`release.rs:371-373`). Evidence: `gh run view 48327354567 --log-failed`; `license-check.yml:18-20`; `deny.toml:30-42`. "CI red on every push" is true only of License Check. Impact: red CI hides regressions, the gate's `deny` cell fails for 1.1, and the signer and recupdate are built from these lock files.
- **UPD-04.** Evidence: `distro/keys/release/README.md` ("Today this folder holds `2026-11.pub` alone: no root key and no list"); `trust.rs:370-375` (with no `*.root.pub` the online list is never fetched, `checked = true`); `docs/release-keys.md:24-31`. Revocation starts to work only once a release that carries a root key is installed, and that release is itself signed by `2026-11`. The owner's plan to sign 1.1 with `2026-11` is a decision and is not the finding. The finding is that the 1.1 base could already carry the root public key. 1.0 systems are unaffected: they verify with their own `2026-11.pub`. Interaction with UPD-09: a root key without a floor makes the 404 path count as "checked", so ship the root key and the first list together.
- **UPD-06.** Evidence: `gh api repos/LevitateOS/releases/branches/main/protection` returns 404 (also `sources`, `mirror`); `rules/branches/main` and `rulesets` are `[]` (org rulesets need `admin:org`, not checked). The login has `admin: true, push: true` with scopes `admin:public_key, gist, read:org, repo`. It is the org owner's own account, so "take write access away" means a second account or rules that bind admins. Impact: a compromised or mistaken session cannot forge a signature, but can delete or freeze channel files, roll back to an older validly signed channel, delete `revoked.json`, or replace assets before a channel points at them. Availability and freeze attacks are the cheap ones.

### 4.4 Running system and base apps (DSK)

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| DSK-01 | high | merged into UPD-01 | | confirmed (one evidence line wrong) |
| DSK-02 | medium | Recdirstat's Systems page rejects every answer from the real recab: status schema 11 vs 12, comparison schema 1 vs 2 | Accept at or above the known version, update fixture to 12/2, add a fixture-equals-constant check | confirmed |
| DSK-03 | medium | Desktop polkit rules answer YES to every active local user for time zone and system-wide NetworkManager connections; Fedora allows these only for wheel | Add `subject.isInGroup("wheel")`, or document the decision | partly (text corrected) |
| DSK-04 | low | GUIs call `pkexec` and the program by bare name, resolved through the user's PATH, which has the user's package bin first | Absolute `/usr/bin/pkexec` and `/usr/bin/<tool>` | partly (was medium) |
| DSK-05 | low | After the first 1.0-to-1.1 update, going back to the 1.0 root brings back old passwords and users; the atomic-updates page says settings are kept | Known-issue line; caveat on the page | confirmed |
| DSK-06 | info | `rec-apps.rhai:44` says the installer places the Recab app and Updater. Programs and policies come from the base; only launchers and icons from the installer | Reword the step text | partly (was low) |
| DSK-07 | low | A "locked" boot (settings mount failed) silently brings back install-day accounts and passwords; docs never mention the locked state | Use the stored account files as temporary mode does, or document it | found by verifier (MISSED-DSK-01) |
| DSK-08 | low | "Nothing is deleted" on `recab settings restore` holds only for a while: only the 5 newest set-aside folders are kept, restore moves `before-<serial>` rather than copying it, and a retried or `--reinstall` update of the same serial overwrites the good pre-update snapshot | Keep the snapshot; do not replace `before-<serial>` | found by verifier (MISSED-DSK-02) |

Details:

- **DSK-02.** Evidence: `tools/recab/src/ab.rs:26` `STATUS_SCHEMA_VERSION = 12`; `compare.rs:19` `COMPARISON_SCHEMA_VERSION = 2`; `tools/gui/disk/src/systems.cpp:462-466` (`schema != 11`) and `:318-321` (`!= 1`); fixture `tools/gui/disk/fixtures/recab:8,131,171` still 11 and 1; `window.cpp:56,474-480`. The Systems page is built only on two-root systems, so the failure is certain on every A/B install. Impact: the A/B comparison tab shows "recab answered in a form this window does not know". The disk scan itself works. The recab app reads 12 (`gui/recab/src/status.cpp:9`).
- **DSK-03.** Evidence: `recipes/look.rhai:201-208` (`timedate1.set-timezone`, `NetworkManager.settings.modify.system` for `subject.active && subject.local`); `recipes/plasma.rhai:153-157` (`kcmclock.save`). Fedora defaults: NetworkManager `settings.modify.system` is `auth_admin_keep`, with YES only for `isInGroup("wheel") && local`; systemd 262 `set-timezone` is `auth_admin_keep`; kde-settings allows `kcmclock.save` only for wheel. Verifier corrections: "set the clock" is not shown, because `timedate1.set-time` is untouched and still asks for the admin password; no Fedora 45 package ships a `kcmclock` polkit action, so that rule is most likely inert. The real exposure is the time zone and system-wide connections (DNS, proxy, VPN for every user). The `look.rhai:195-199` comment shows this is deliberate, so the fix may be a documented decision. The guest is excluded by `00-reclogin-guest.rules`. It matters now because `/etc` is writable on A/B in code (before, saving connections failed).

### 4.5 Public docs (DOC)

The verifier found the website is deployed live. Every "fixed (source)" row is fixed live, and the DOC findings below are live now.

| ID | Severity | Finding | Fix (short) | Verified |
|---|---|---|---|---|
| DOC-14 | medium | Website deployed ahead of its own gate. Two unverified 1.0 remedies are public; `/blog` is proxied | Keep and mark "not yet tested", or roll back (`wrangler pages deployment list --project-name levitateos-docs`); correct README row 25 and carry-over | found by verifier (MISSED-DOC-01) |
| DOC-01 | medium | No support period, EOL policy, `SUPPORT_END` or Fedora 45 to 46 plan | `docs/support-policy.md`, `[support]`, `SUPPORT_END`, runbook section | confirmed |
| DOC-02 | medium | PVR off on all repos; live `releases` SECURITY.md is the old PVR-only text; no org `.github`; most tool repos have no SECURITY.md | Enable PVR, push `docs/releases-repo/SECURITY.md`, org-level default | confirmed |
| DOC-04 | medium | Recipe page claims host-level network isolation; the code grants ports only | Say what is enforced (`runtime-limits.md:58-71`) | confirmed |
| DOC-05 | medium | User docs describe 1.1 behaviour in present tense, live, while 1.0 is the only release | Add "On 1.0" notes per page | confirmed (live today) |
| DOC-07 | medium | Licence page links to two 404 files | Upload the assets or reword the page | partly (live today) |
| DOC-03 | low | README.md has stale status lines | Rewrite sections 3 and 7, or link `release-readiness.md` | partly (was medium) |
| DOC-06 | low | Release-notes type has no "updating from 1.0" field; `levitateos-1.1.json` not started | Add an `updating` list; write the 1.1 file; keep non-fixed limits | partly (was medium) |
| DOC-08 | low | `SECURITY.md:54` and `ChannelPage.astro:44` say channel files carry `issued` and `expires`; the live 1.0 channel has neither | Say "from the 1.1 channel on" | confirmed |
| DOC-09 | low | Stale internal status documents | Dated "superseded" banner; fix README row 04 | partly |
| DOC-10 | low | `RecipePage.astro:286` says Recab is not installed on mutable | "where recab is installed but does not run A/B" | confirmed |
| DOC-11 | low | `/blog` Pages Function forwards every request to `cmsfor.app` (`functions/blog/[[path]].ts:10`); the privacy page does not name it (`PrivacyPage.astro:92-93`) | Name it under third-party hosting | confirmed |
| DOC-12 | low | Public `LevitateOS` repo: secret scanning, push protection and Dependabot alerts off; licence NOASSERTION; no CONTRIBUTING | Turn the three on; add CONTRIBUTING | confirmed |

Details, medium:

- **DOC-14.** Evidence: `carry-over.md:416`; `designs/README.md:45`; `release-readiness.md:379` (the remedies are to be published "once they pass": scenarios `release-1.0-cache-workaround`, `late-update-from-1.0`); live `/releases/levitateos/1.0/` has `RECUPDATE_RECIPE_CACHE_DIR` x2, `RECIPE_CACHE_DIR` x3. No run is recorded. The status documents say the opposite of reality, so the deploy was either unannounced or unintended. Impact: users who hit a dead pin follow two remedies that never ran.
- **DOC-01.** Evidence: `SECURITY.md:5`; `ls docs/support-policy.md` missing; no `SUPPORT_END` outside design 03; `pipeline/source.rs:43-56` writes only HOME, BUG_REPORT and SUPPORT_URL; `release-runbook.md:13-15,43-47`; `designs/README.md:27`. Fedora 45 end of life is expected about Dec 2027, so this is not urgent for 1.1, but 1.1 would be the release that publishes the policy.
- **DOC-02.** The API result, stated plainly: `gh api repos/LevitateOS/<r>/private-vulnerability-reporting` returns exactly `{"enabled":false}` for LevitateOS, releases, recipe, website, desktop-apps, recipes and recab. The verifier also checked recupdate, reclogin, recpart, recinit, recstrap, distro-builder, distro-contract, docs-content, ginux, sources, release-key, tui-root, prebuilt and install-tests: all `{"enabled":false}`. There was no permission error and the token is admin. `gh api repos/LevitateOS/.github` is 404. The first `Contact:` in the live `security.txt` is the PVR URL, which does not work while PVR is off; the email line follows. `SECURITY.md:11-13` offers the email, which limits the damage. The publish gate will block 1.1 until PVR is on or an override reason is given.
- **DOC-04.** Evidence: `RecipePage.astro:93,94,98,102-108` (verifier's lines); `tools/recipe/src/needs/contract.rs:155-176` (`backend()` returns `"shared"` whenever any port is granted); `runtime-limits.md:58-71`: "can connect to any address on a granted port". Host-level limits exist only for Recipe's own HTTP client. This is the security headline of the Recipe pitch for agent-written builds. The storage-cap claim now holds.
- **DOC-05.** Evidence: `07-post-installation.ts:44`; `03-atomic-updates.ts:22,41,58,66,70`; `08-updating.ts` (only line 40 names a version); `limits.json` `etc-readonly-ab` applies to 1.0. The live page `/docs/post-installation/` already serves `/var/lib/recab/etc/upper`, so 1.0 users read 1.1 instructions today. "Deploy docs only with the 1.1 publish" is moot; the per-page "On 1.0" note is what is left.
- **DOC-07.** Evidence: `LicensesPage.astro:34,39` name `THIRD-PARTY-LICENSES.txt` and `SOURCES-MIRROR.txt` as extra assets of the 1.0 release; `gh release view levitateos-1 --json assets` lists neither; `curl -L` of both URLs returns 404. The on-request written offer in the same paragraph (`:37`) still stands, so medium. Fix: `release sources` backfill (`xtask/src/tasks/release/mod.rs:191-199`) or reword.

## 5. Suggested order of work

Dependency-ordered, LevitateOS only. Write all code and text first. Run verification once, when everything is written. No step is "rebuild the ISO to prove X" on its own.

1. **Housekeeping that blocks the gate.** Bump or dated-ignore the advisory crates and fix the six `install-docs` snapshots (UPD-02). Do this before the 1.1 signer and tools are built.
2. **Turn on private vulnerability reporting and push the corrected releases-repo SECURITY.md** (DOC-02, OS-09). Put the notes URL and limits in the GitHub release body (IMG-08).
3. **Correct the public text that is live now:** "On 1.0" notes (DOC-05); the licence page (DOC-07, or upload the assets in step 6); mark the two remedies "not yet tested" or roll the deploy back, and fix the status documents (DOC-14); network wording (DOC-04); channel dates (DOC-08); the Firefox wording (IMG-01); README and status docs (DOC-03, DOC-09, IMG-07); Recab-on-mutable text (DOC-10); the cmsfor.app line (DOC-11); repo settings (DOC-12).
4. **Small code fixes, no design needed:** Disk app schema (DSK-02); absolute `/usr/bin/pkexec` and tool paths (DSK-04, OS-41); the polkit decision (DSK-03); safe-graphics boot entry (INS-02); serial equality check in `recab update` (UPD-11); keys from `git ls-files` and record `--allow-unpushed` (UPD-12, UPD-13); `kind` on the revocation list and the 404 rule (UPD-08, UPD-09); locked-mode accounts and restore snapshots (DSK-07, DSK-08); `Boot####` numbering, ESP room check, shared-ESP loader rule, non-ext4 other root (INS-06 to INS-09); clear device names for cloned disks (INS-04); chrony pool (IMG-06); token scope docs (UPD-05); branch protection and a second account (UPD-06).
5. **Decide the 1.0 source question** (UPD-03): withdraw the 1.0 ISOs after 1.1, run the backfill with a stated gap, set `release_serial` before more source uploads, mirror busybox 1.35.0 source.
6. **Write the 1.1 content:** `levitateos-1.1.json` with an "updating from 1.0" list (guest off after update, first update runs 1.0 code, mixed roots after rollback, DSK-05) and the limits that remain (DOC-06, INS-05); ship the root public key in the 1.1 base together with the first revocation list (UPD-04, UPD-09); a kernel end-of-life or age guard (IMG-02); the pinned expiry workflow and a status cell (UPD-07).
7. **One verification round** when steps 1 to 6 are written: build the release candidate and run the release-level gate on it in A/B and mutable mode (G1): `update` from the published serial-1 ISO, `update-bridge`, `ab-*`, `machine-state*`, `settings-fallback`, `guest-session`, `release-1.0-cache-workaround`, `late-update-from-1.0`. Keep the report as the publish input.
8. **Publish 1.1** with the gate report (LEV-03). Deploy or confirm the site against the published release. Withdraw the 1.0 ISOs (UPD-03).
9. **Make the cadence real:** support policy and `SUPPORT_END` (DOC-01, X-01); scheduled relock, advisory watch and Firefox and kernel targets (LEV-03 phases 2-3); keep the channel refreshed before the 45-day expiry.
10. **Hardware reach, in the order users hit it:** microcode (LEV-05); TRIM, swap or zram, locales, A/B sizing (X-09, LEV-12, LEV-13, LEV-14); fwupd refresh and printer drivers (X-06, X-07); kernel hardening and Avahi defaults (IMG-03, IMG-04).
11. **Encryption, Secure Boot and MAC policy** (LEV-06, LEV-07, LEV-11).
12. **Daily-driver completeness and accessibility:** user data backup (X-02); login screen and installer accessibility, translations, input methods (X-03, X-04, X-05, OS-36, IMG-05); GUI Stop, close and CI fixes (REC-09, RDS-01, RAB-18, RDS-02).

## 6. How this audit was made

- Five area auditors (Sonnet) each covered one area: image and base, install and boot, update and release, running system and base apps, public docs. Each re-checked the prior findings for its area and added new ones.
- Five adversarial verifiers (Opus), one per area, re-read the cited code and the live public state for every finding. Each returned confirmed, partly (with corrected text and severity) or refuted, checked prior statuses, and added missed findings. Where a verifier corrected an auditor, the verifier's text and severity are used here. Findings the verifiers added are marked "found by verifier".
- Everything was read-only. Nothing was built, booted or installed, and no VM or real hardware was used. Read-only `gh api` and `gh release view` calls, `curl` of public pages and release files, and `gh run view --log-failed` were used. The verifiers also read cached Fedora 45 RPMs in `.artifacts/rpm-cache/fedora-45` (nothing run) and the built system rootfs and kernel `.config` in `.artifacts`.
- The verifiers read the tree while a `release` build for LevitateOS (pid 380087) and an AcornOS test-install-base build were still running, between 16:18 and 16:21 CET on 2026-12-09. Scenario records and gate reports may appear after that. A "no run record" statement is true for that window only.
- The tree is the superproject at 9273e2f8. Submodule pins: tools/gui 18dcd42, tools/recab 73c0a38, tools/recinit 8118ce6, tools/reclogin 11aff9d, recipes 04b1b3a.
- Merging judgement calls: DSK-01 and UPD-01 are one finding. MISSED-IMG-02, UPD-07 and the LEV-09 note are one finding. MISSED-IMG-01 and the docs verifier's 1.0 release body point are one finding (IMG-08). DOC-02 (new: stale releases-repo text, missing SECURITY.md files) and the prior OS-09 are counted separately, once as a new finding and once as a prior status. Where the inputs disagreed and no verifier settled it (OS-12, OS-17, RAB-15, X-01, LEV-01 partly vs fixed in code), the table says so and the status shown is a judgement.
- Not checked: whether the installed initramfs carries every applet beyond the build-time check, how `systemd-sysusers` and `systemd-machine-id-setup` behave on the overlay, whether Fedora's `system-auth` keeps `nullok` and has no `pam_faillock`, the persistent journal on installed systems, org-level GitHub rulesets (needs `admin:org`), real firmware behaviour of the `Boot####` writes, and whether `fstrim.timer` exists in the image beyond the built rootfs wants directories.

## Appendix: refuted findings

| ID | Claim | Why refuted |
|---|---|---|
| INS-01 | `recab init` cannot be retried when any user exists | The refusal fires only when root A's `/home` is a real directory. On LevitateOS it never is: `/home` is a symlink to `var/home`, set unconditionally (`distro/builder/os-recipes/installed-system.rhai:344-350`, called at `:478`). recsetup creates `/var/home` (`recsetup/plan.rs:226-239`). `homes()` skips a symlinked `/home` (`recab/src/installation.rs:98-100`), and for `root` an existing `/var/roothome` only hits `continue` (`:106-115`). The rest of the retry is idempotent (`Verdict::Retried` at `slot_b.rs:72-74`, remount at `installation.rs:213-215`, `render_fstab` at `immutable.rs:116,129-133`). |
| DOC-13 | No record of the trademark search or licensing review | The owner did both (stage-0 steps, `release-readiness.md:225-226`). A missing written record is not a production-readiness defect, and nothing user-facing depends on it. |

Parts of other findings that the verifiers refuted: the IMG-06 claim that the privacy page is wrong (it names `2.fedora.pool.ntp.org`, `PrivacyPage.astro:52`); the DOC-03 claim that "recab and the Recab app reach only an A/B installation" is false (it is true for the app, `install.sh:86-91`); the UPD-04 text about `2026-11` being exposed and the serial-cap remark (owner decision; a key holder signs any serial); the UPD-07 claim that 1.1 clients show a stale warning from the 1.0 channel (moot); the auditor's busybox "no source for the binary shipped" (overstated, UPD-03); the DSK-06 claim that the other mode's app program is unlisted (`schema.rs:306-339` lists it).
