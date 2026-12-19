# Production readiness designs

This folder holds design notes only. Nothing in it is built. Nothing was booted, run or committed for it. The notes are dated 2026-12-07. They answer the production readiness audit, [../production-readiness-audit.md](../production-readiness-audit.md), which lists 173 findings. There is one note per topic, 27 in all. Each note reads the code as it is today and cites file and line. An independent Opus reviewer checked each design against the code. Then the designer revised the note. Every note now ends with a "Review response" section. Its "Owner decisions" section was updated in the same pass.

**All decisions are taken.** On 2026-12-07 the owner accepted every recommended answer, X1 route (a) included. The two conflicts are settled below. The owner's stage-0 steps were all done before 2026-12-07.

## Implementation status

One row per topic. The lead updates a row whenever a topic changes state. Statuses:
- **done:** committed and pushed.
- **part:** some parts committed; the row says which.
- **accepted:** reviewed and accepted, waiting for the batch commit.
- **in review:** written, review or fix round running.
- **implementing:** being written.
- **not started.**

Nothing has run in a VM yet; every topic still needs the verification round (builds plus all scenarios on both OSes).

On 2026-12-08 the pre-build jobs are in progress: the mirror (2605/2605 files; `check` passes) and both font-bearing kernels are done, On 2026-12-09 **build 1 is green for both variants** (`levitateos-x86_64-test-release.iso` and `acornos-x86_64-test-release.iso`), and the owner-approved prebuilts block has run: the tools, TUI, desktop-apps and login-screen prebuilts are published (the Acorn login-screen after Ginux `dbdeb471` made musl's membarrier SIGSYNCCALL `tkill`/`tgkill` fallback work), `rec-apps` and `login-screen` are pinned and committed with the 2026-12-09 prebuilts and licences, and the recipe index is regenerated. **Build 2 was green for both variants** (`A2GyYZiWwak1rli3` Levitate, `A2H13LxeUMpzaRm6` Acorn) from the rebuilt images at `dbdeb471`. The first verification pass found a false live-media preflight failure (the test-tree sshd enablement and the rootfs `/etc/tmpfiles.d/sshd-local.conf`); it is fixed at `9273e2f8`. **The final accumulated build is green for both variants** from `2ad3994b`, with the UPD/DSK/INS fixes and the source asset-name sanitization: Levitate's release is `A2HBvnMUHmH4CClS` with test-base-rootfs `A2HI2PAkQODqahtV`, test-live-ssh `A2HIArTeSorkB7nd` and test-install-base `A2HIZk7cyS84cD9k`; Acorn's release is `A2HJBIbcwDyIe8e6` with test-base-rootfs `A2HMOo18cVXlAHyK`, test-live-ssh `A2HMYp5cPNRGC3az` and test-install-base `A2HMpdTN2vnNCzGO`. Both source indexes pass. The verification round is 6 pass / 8 fail / 1 skip for Levitate and 6 pass / 9 fail / 1 skip for Acorn: the live ISO, tools, A/B install, install-guards and Levitate's release-media pass; the remaining failures are the initramfs's e2fsck now naming the state filesystem `STATE:` instead of `/dev/vda4`, the installed-system base comparison, the other-root write lock, and Acorn's release-media boot stall. The next round fixes those checks/behavior and rebuilds from the newer master (LUKS2 and the microcode pin). The 1.0 sources backfill is blocked by two 1.0 release gaps (the missing runtime OCI images and the gone firefox/libyuv sources) for an owner decision.

On 2026-12-07 the owner paused new topics: the in-flight ones (04, 09, 10, 11, 12 phase 1, 14, 16's recab parts, 21 parts 2/4/3) are finished, committed and pushed. Then work stops until a new go.

| topic | status | commits | open |
|---|---|---|---|
| 01 Per-machine state | done | 44047d9d, c5f03f08 | |
| 02 Release key and channel trust | done | 44047d9d, c5f03f08 | the owner installs the signer and encrypts the key before the 1.1 publish; `2026-11` signs 1.1; private vulnerability reporting is still off |
| 03 Security update process | part | 44047d9d (phase 1 and X1) | phases 2–3 not started |
| 04 Source and licence compliance | done | c7dc7805, c5f03f08 | LevitateOS/sources exists and holds 2 buckets, about 1020 assets; collection is done. The 1.0 backfill is blocked by two 1.0 release gaps (the missing runtime OCI images and the gone firefox/libyuv sources) for an owner decision |
| 05 Durable pinned inputs | done | 44047d9d, c5f03f08 | mirror synced 2605/2605; `check` passes; the `--upstream` scan last passed at 2604 |
| 06 Repo licences and trademark | done | 9f8925f9, 44047d9d, c5f03f08 | rec-apps FILES rows wait for the prebuilt republish |
| 07 Recipe catalog trust | not started | | |
| 08 Standalone Recipe | not started | | |
| 09 Recipe root safety | done | c7dc7805 (Ginux fork 9a7f723e) | — |
| 10 Guest and login security | done | c7dc7805 | login-screen PLACED row held until the login-screen prebuilt republish; D3 release-notes line open |
| 11 Live media without test hooks | done | c7dc7805 | the 1.0 live-media notice waits for publish |
| 12 UEFI boot chain and Secure Boot | part | c7dc7805 (phase 1) | phase 2 (signing) not started |
| 13 Disk encryption | not started | | |
| 14 A/B rollback robustness | done | c7dc7805, c5f03f08 | release-notes line for mixed 1.0/1.1 roots |
| 15 Mutable updates and the Updater | not started | | |
| 16 Installer flow safety | done | 44047d9d (resumable recsetup, equal A/B slots, guards, boot-setup app, disk list); c7dc7805 (recab's root B check and --slot-b-erase); c5f03f08 (boot-setup wording) | — |
| 17 Disk sizing, swap, TRIM | not started | | |
| 18 Hardware enablement | not started | | |
| 19 Kernel and MAC hardening | not started | | |
| 20 Languages and accessibility | not started | | |
| 21 Testing and CI | part | c7dc7805 (part 1's pins step, parts 2, 3, 4, part 5's checklist, collector and the gate/record writers); c5f03f08 (gate matrix at the report commit, inherited-fd lock, update-bridge cells) | part 1's desktop-apps CI, `host-tools`, `check privileged` and the `verify-installation` step in `other-root`; part 5's `optional-recipes` (Steam and codecs) and the wording that waits on it; part 6 not started |
| 22 Qt apps and privileged processes | not started | | |
| 23 Recdirstat correctness | not started | | |
| 24 recab contract and stand-in overrides | done | f12d95e1, c5f03f08 | — |
| 25 Docs, website, security reporting | part | a3f31694 (internal docs, security texts); website 6276978 (notes JSON and limits, privacy connections, security contact, local badge); content 81d24c7 (updating page); c5f03f08 (tested, bodies, security gate, privacy-host check, recupdate switch, os-release URLs, 1.0 errata) | the 1.0 release bodies and the website deploy wait for publish; private vulnerability reporting is off; the 1.1 notes wait for 1.1 |
| 26 Catalog gaps | not started | | |
| 27 User data backup | not started | | |

Held changes and follow-ups that wait for the owner's go are listed in the lead's carry-over notes; each also appears in its row above.

## Topics

"Highest severity" is the highest audit severity among the topic's findings. "Size" is the designer's estimate (S, M, L, XL). "Designer" is the model that wrote and revised the note. "Review points" counts the reviewer's points in the note's Review response: accepted / declined. "In part" means a point was accepted with a part declined. Standing facts from the brief (recab outside the base, no unit tests) and uncovered-finding notes are not counted.

| # | Topic | Findings covered | Highest severity | Size | Designer | Review points (acc. / decl.) | Still partly solved |
|---|---|---|---|---|---|---|---|
| 01 | [Per-machine state on A/B, protecting the other root](01-per-machine-state.md) | LEV-01, ACO-03, RAB-01, OS-23, LEV-08, OS-26, RAB-09, RAB-13 | blocker | L | fable | 21 / 0 (2 in part), two reviewers | Needs X1. First update runs 1.0 code. fstab sharing (D5) waits for a boot test. |
| 02 | [Release key, backup key, revocation, channel freshness](02-release-key-and-channel-trust.md) | OS-01, LEV-04, OS-10, LEV-09, OS-28, OS-27, OS-29 | blocker | L | opus | 9 / 0 | 1.0 trusts only key `2026-11` until it updates. A fake passphrase prompt is only fixed by a hardware token. |
| 03 | [Security update process, support period, AcornOS update path](03-security-update-process.md) | ACO-01, LEV-03, ACO-04, ACO-07, OS-13, REC-08, X-01 | blocker | L (phase 1 M–L) | opus | 12 / 0 | Whether 1.0 code can do the first update is known only after the `update` scenario. |
| 04 | [GPL corresponding source and licence notices](04-source-and-licence-compliance.md) | OS-02, ACO-02, ACO-06, LEV-15, REC-19, REC-39 | blocker | L (XL if Rocky images need more) | opus | 8 / 0 (1 in part) | 1.0 busybox config cannot be recovered. |
| 05 | [Durable pinned inputs (mirror, Koji, retired URLs, TOFU)](05-durable-pinned-inputs.md) | ACO-05, REC-07, REC-22, REC-35, REC-40 | high | L | opus | 8 / 0 | The 1.0 Recipe has no mirror; late 1.0 updates need a manual remedy. muse and antigravity stay TOFU. |
| 06 | [Licence files for desktop-apps and recipes; trademark](06-repo-licences-and-trademark.md) | REC-11, RAB-04, X-10, RDS-02 (licence half) | high | S (a rename would be XL) | sonnet | 4 / 0 | 06.6 follows the trademark search result. recab-gui and updater-gui `--help` line needs X1. |
| 07 | [Recipe catalog trust (seals, rollback floor, warnings)](07-recipe-catalog-trust.md) | REC-01, REC-02, REC-23, REC-24, REC-43 | high | L | opus | 10 / 0 | A server attacker can freeze clients for up to the seal lifetime. |
| 08 | [Standalone Recipe: signed packages, installer, updates, sudoers](08-standalone-recipe-distribution.md) | OS-11, REC-03, REC-04, REC-12, REC-17, REC-18, REC-29, REC-31, REC-34 | high | L | opus | 10 / 0 | 0.2.0 users must re-run the installer. No native package signatures. |
| 09 | [Recipe root-run safety (symlinks, journal, receipts, Ginux limits)](09-recipe-root-safety.md) | REC-06, REC-14, REC-15, REC-16, REC-20, REC-28, REC-30 | high | L | opus | 11 / 0 | First update has no journal. Network per port and shared uid are accepted non-boundaries. |
| 10 | [Guest session security and defaults](10-guest-and-login-security.md) | LEV-02, ACO-08, LEV-10, OS-25 | high | M | opus | 5 / 0 (1 in part) | 1.0 needs the published `guest = off` notice until the update. |
| 11 | [Release live media without test hooks](11-live-media-hardening.md) | OS-15, LEV-18, OS-34, LEV-19 | medium | M | sonnet | 5 / 1 (1 in part) | The 1.0 ISOs keep the hook; only a notice protects them. |
| 12 | [UEFI boot entries, ESP safety, systemd-boot, Secure Boot](12-uefi-boot-chain-and-secure-boot.md) | LEV-07, OS-05, OS-04, RAB-03, OS-16, OS-22, RAB-10, OS-32, RAB-14, OS-35, RAB-11 | high | XL (phase 1 L, phase 2 XL) | opus | 10 / 0 | BIOS half of OS-05 deferred. LEV-07 only with phase 2. A/B recab parts need X1. |
| 13 | [Disk encryption (LUKS2)](13-disk-encryption.md) | LEV-06, OS-06, ACO-10 (encryption part) | high | L | opus | 9 / 0 (1 in part) | 1.0 systems need a reinstall to encrypt. TPM2 unlock waits for 12. |
| 14 | [A/B rollback robustness](14-ab-rollback-robustness.md) | RAB-02, RAB-05, RAB-06, RAB-07, RAB-08, RAB-17 | high | L | opus | 9 / 0 | Needs X1. First 1.0 → 1.1 hop is unprotected. No watchdog for silent kernel hangs. |
| 15 | [Mutable update atomicity, update tooling, the Updater](15-mutable-updates-and-updater.md) | OS-12, OS-14, OS-20, ACO-14, OS-31, OS-37, OS-38, OS-39, OS-40, OS-41, OS-42 | high | L | opus | 8 / 0 | First update runs 1.0 code. Boot-time finish protects from 1.1 on. Updater fixes need X1. |
| 16 | [Installer flow: root B, boot step, interrupted steps, disk list](16-installer-flow-safety.md) | OS-03, OS-07, OS-21, OS-33 | high | L | opus | 8 / 0 | 1.0 ISOs keep the old flow; a website warning covers them. |
| 17 | [A/B root sizing, swap/zram, TRIM](17-disk-sizing-swap-trim.md) | LEV-14, ACO-16, OS-18, LEV-12, ACO-12, OS-19, X-09 | medium | M | sonnet | 6 / 0 | recab space check and trim need X1. AcornOS waits for its update path. |
| 18 | [Microcode, hwdb, Bluetooth audio, lock on suspend, firmware, printing](18-hardware-enablement.md) | LEV-05, ACO-09, OS-24, ACO-13, ACO-15, X-06, X-07 | high | L | sonnet | 6 / 0 | 1.0 has no microcode until it updates. New groups need a manual install on 1.0. |
| 19 | [Kernel hardening and MAC (SELinux, module signing, kexec)](19-kernel-and-mac-hardening.md) | LEV-11 | medium | L | opus | 7 / 0 (2 in part) | AcornOS has no MAC in 1.x. SELinux is permissive in its first release. |
| 20 | [Languages, input methods, accessibility](20-i18n-and-accessibility.md) | LEV-13, X-03, X-04, X-05, REC-25, OS-36, RDS-16 | medium | XL | opus | 8 / 0 | Recab app and Updater stay English on 1.0 until X1. Catalogs ship only with a reviewer. |
| 21 | [Test and CI strategy](21-testing-and-ci.md) | OS-08, ACO-11, REC-05, REC-10, RDS-02, RDS-03, LEV-17, OS-17, OS-30, REC-13, REC-27, RAB-15, LEV-21 | high | XL | opus | 9 / 0 | "On push" suites run nightly, not per push. Hardware rests on two owner laptops. |
| 22 | [Qt apps: stopping pkexec runs, close during work, paths, schemas](22-gui-privileged-process-control.md) | REC-09, RDS-01, RDS-07, RAB-18, RAB-19, REC-37, REC-38 | high | L (near XL with its section 8) | sonnet | 8 / 0 | 1.0 apps run the first update with the old behaviour. No re-attach after a restart. |
| 23 | [recdirstat correctness, safety and naming](23-recdirstat-correctness.md) | RDS-04, RDS-05, RDS-06, RDS-08, RDS-09, RDS-10, RDS-11, RDS-12, RDS-13, RDS-14, RDS-15, RDS-17 | medium | M | sonnet | 8 / 0 | Staleness signal on 1.0 installs needs X1 and 01. |
| 24 | [recab contract docs and stand-in overrides](24-recab-contract-and-testing-hooks.md) | RAB-12, RAB-16 | low | S | sonnet | 6 / 0 | 1.0 recab keeps the overrides until X1. |
| 25 | [Docs, release notes, website, security reporting](25-docs-website-truth.md) | OS-09, LEV-16, X-08, LEV-20, ACO-17, ACO-18, ACO-19, ACO-20, OS-43, REC-33, REC-41, REC-42 | high | M | sonnet | 9 / 0 | Recab app line needs X1. |
| 26 | [Catalog gaps: everyday apps, NVIDIA, AI-tool self-update, NO_COLOR](26-catalog-gaps.md) | REC-21, REC-26, REC-32, REC-36 | medium | L | sonnet | 7 / 0 | NVIDIA driver waits for 19. Updated machines do not get new default apps by themselves. |
| 27 | [User data backup](27-user-data-backup.md) | X-02 | medium | L (phase 1 M) | opus | 7 / 0 (1 in part) | System settings backup waits for 01. Live SQLite files can be copied half-written. |

Designers: fable 1 topic (01), opus 17 (02, 03, 04, 05, 07, 08, 09, 10, 12, 13, 14, 15, 16, 19, 20, 21, 27), sonnet 9 (06, 11, 17, 18, 22, 23, 24, 25, 26).

## Decision X1: shared programs on installed systems

**Decided 2026-12-07: route (a).** Thirteen decisions in the notes are this one question.

**The fact.** recab, the Recab app (`recab-gui`) and the Updater app (`updater-gui`) are not in `base.tar.zst`. recsetup copies them from the live medium at install time: recab to `/usr/bin/recab` (`tools/recstrap/src/bin/recsetup/plan.rs:20-22`, `:626-640`), the Recab app from the A/B-only tree and the Updater from the mutable-only tree (`distro/contract/src/schema.rs:282-310`). The base never carries them, and `rec-apps` filters them out (`recipes/rec-apps.rhai:6-11`). So no update ever replaces them on an installed 1.0 system. Every recab fix in every topic, and every fix to those two apps, reaches 1.0 systems only by a reinstall today.

Note 25 says the Updater "is in the base". That is wrong; notes 15 and 20 and `schema.rs` show it is not. Topic 25's text must follow X1.

**The decisions that are X1.** Each of these points here; answer X1 once.

| Decision | What it asks | Route it recommends |
|---|---|---|
| 01.8 | recab and the Recab app ship in the base | (a) |
| 03.10 | recab, `recab-gui`, `updater-gui` in every base, launchers by kind | (a) |
| 06.7 | the recab delivery route also carries `recab-gui` and `updater-gui` | any; same route for all |
| 12.12 | recab and the Recab app in the base, `recab-started` gated on `/usr/lib/recab/immutable` | (a) |
| 13.11 | take the shared decision before the first encrypting release | (a), via 14.9 / 24.5 |
| 14.9 | recab in `base.tar.zst` for both OSes and both modes from 1.1 | (a) |
| 15.11 | the Updater in `base.tar.zst` on both modes | (a) |
| 17.8 | recab in the base, the installer stops copying it | (a) |
| 20.9 | `rec-apps` installs `recab-gui` on A/B and `updater-gui` on mutable | (c) |
| 22.8 | Recipe groups `ab-tools` and `updater-app` | (b) |
| 23.8 | one A/B-only release group for recab, its service, app and policy | (b), variant applied with the release |
| 24.5 | recab in the base of both OSes | (a) |
| 25.15 | ask topic 03 or 24 to own it; say "reinstall" meanwhile | none |

Topics 02, 04, 05, 07, 08, 09, 10, 11, 16, 18, 19, 21, 26 and 27 need no new recab. They state that and move on. Topic 19's recab extras, topic 21's `recab_on_updated_disk` fact and topic 27's Recab-app status line follow X1.

**The three routes.**

| | (a) In the base of both OSes | (b) Recipe groups `ab-tools` / `updater-app` | (c) Inside `rec-apps` |
|---|---|---|---|
| Recommended by | 01, 03, 12, 13, 14, 15, 17, 24 | 22 (23 as a release-group variant) | 20 |
| Covers | recab, Recab app, Updater | recab, Recab app, Updater | Recab app and Updater only, not recab |
| How a 1.0 system gets it | **Automatic.** The first update (run by the 1.0 recab or recupdate) writes the new files into the new root. They run from its first boot. | **One manual line** after the first update: `sudo recipe --system install ab-tools` (A/B) or `updater-app` (mutable). Then every update keeps them current. 23's variant would be automatic, but `apply-release` installs only groups a root already holds (26), so it needs a new Recipe rule. | **Automatic on desktops**, because `rec-apps` is a held group that `apply-release` reinstalls. Base systems without `rec-apps` get nothing, but they have no desktop. recab itself still needs (a) or (b). |
| Cost on mutable | An inert recab (~2 MB) and Recab app with no launcher. `recupdate notify-user` decides A/B by whether `/usr/bin/recab` exists (`tools/recupdate/src/notify.rs:55`); it must test the A/B marker instead. The contract line "a mutable install has no recab" (`distro/contract/src/registry.rs:188`) becomes "runs no recab". | None. | `rec-apps` contents vary by install kind. |
| Other work | The base excludes `usr/lib/recab/` (`tools/recipe/src/release.rs:25`, `:243-244`). The binary and app live outside it, but the per-install marker inside it must stay excluded. recsetup's copy step goes. | Two group recipes, a recab prebuilt, recsetup change, release-note text, a Recipe app notice. | `rec-apps` stops filtering the two apps; installer installs `rec-apps` instead of copying. |
| Takes over the installer's unowned files | The base apply's rule (below). | The group install over files no receipt owns: not checked by any note. | Same as (b). |

**What stays unproven.** Every route must replace files that the 1.0 installer placed and that no receipt owns. The 1.0 Recipe has a rule for the base: when the base starts carrying a path no package owns, outside `etc/`, the release's file replaces it (`tools/recipe/src/system.rs:809-820`; the comment names "the installer's recab"). Note 24 says it landed in `7723639` on 2026-11-15, before 1.0 was published. Note 17 read `plan_base` and could not confirm the takeover from the code. No note checked that a group install, routes (b) and (c), takes over such files at all. Nothing has run.

**The scenario that proves it.** Topic 03's `update` scenario, started from the published serial 1 ISO (not a rebuild), on an A/B install and on a mutable install, for both OSes. After the update and the reboot into the new root, it asserts that `/usr/bin/recab`, `/usr/bin/recab-gui` and `/usr/bin/updater-gui` have the release's hashes and that Recipe's receipt owns them. Topic 01's `machine-state-1.0`, topic 17's `update-from-1.0` and topic 22's `ab_tools_on_1_0` step are the same check from three sides; run it once, in 03.

**Recommendation: route (a)** for recab, the Recab app and the Updater on both OSes and both modes, with launchers and `recab-started` only on the matching kind (12.12). It is the only route that is automatic, it is the one the 1.0 Recipe has an explicit rule for, and eight topics already assume it. Change `notify.rs:55` to test the A/B marker, and keep `usr/lib/recab/` out of the base. Gate it on the scenario above. If the scenario shows the 1.0 Recipe does not take over the files, fall back to (b): ship `ab-tools` and `updater-app`, and put the one manual line in the release notes. Route (c) is not recommended: it leaves recab itself out. Until X1 lands in a published release, the release notes of any release that changes recab or the two apps say that 1.0 systems keep the old ones.

## Owner decisions

**Decided.** On 2026-12-07 the owner accepted every "Rec." answer below, X1 route (a) included, and settled the two conflicts as written under "Conflicts". The list is kept as the record of what was decided.

Answer by number, for example "02.4 yes" or "X1 (a)". "Rec." is the designer's recommended answer. "Flag" names a decision in another topic that this one depends on or conflicts with. Decisions marked **→ X1** are answered by X1. Gaps in the numbering are decisions the revision removed. The full text is in each note's "Owner decisions".

### Conflicts (settled 2026-12-07)
- **04.1 / 04.2 / 05.1.** Settled: both the source store and the pin mirror are GitHub release assets in the LevitateOS org, with no R2. The sources stay in `LevitateOS/sources` (bucket releases plus `index.tsv`, as 04 designs it). The pin mirror is `LevitateOS/mirror` (releases `sha256-00` to `sha256-ff`, assets named by digest, as 05 now designs it). Both are filled from the same local builder store and uploaded the same way, as GitHub release assets with `gh`. 04 and 05 are edited to agree.
- **04.13 / 11.3 / 16.6.** Settled: 04.13 wins. The 1.0 ISO and `boot.tar.zst` are withdrawn once 1.1 (serial 2) is on `stable`. 11.3 (keep the 1.0 ISOs marked superseded) and 16.6 (withdraw them from the download page later) give way to it: until the withdrawal, 11's notice and 16's website warning cover the 1.0 media; after it, the 1.0 media are gone from the GitHub release and the download page.

### 01 Per-machine state
- **01.1** All of `/etc` is writable machine settings, shared by both roots through one overlay? Rec.: yes. If no, mutable becomes the default.
- **01.2** Grow recab's contract (REQ-7, `other.json`, four commands, three flags, saved settings)? Rec.: yes.
- **01.3** A second "shipped settings" boot entry per root, using today's accounts? Rec.: yes.
- **01.4** A hand-changed other root: refuse (override `--discard-changes`)? Rec.: refuse.
- **01.5** `/etc/fstab` stays the root's file for now? Rec.: yes; choose a shared form after a boot test.
- **01.6** Rollback keeps current settings; `recab settings restore` brings back the saved ones? Rec.: accept and document.
- **01.7** State the limit in the 1.0 notes now instead of switching to mutable? Rec.: yes.
- **01.8** → X1.
- **01.9** Leave retired policy files on the first updated root for one cycle? Rec.: leave them.
- **01.10** Certificate store rebuilt from the root's bundle at each boot? Rec.: yes.

### 02 Release key and channel trust
- **02.1** Release key `age`-encrypted, decrypted only by a root-owned signer binary; hardware token later? Rec.: yes.
- **02.2** Retire `2026-11`: ship `2026-12` in 1.1, cut-off 90 days after 1.1, drop the `.pub`, do not revoke? Rec.: yes. Flag: 03.2 sets the 1.0 end date.
- **02.3** One root key on two USB sticks plus paper, in two buildings? Rec.: yes.
- **02.4** Channel expiry issued + 45 days, monthly refresh? Rec.: yes.
- **02.5** Expired channel only warns? Rec.: yes.
- **02.6** Online revocation check for `apply` and `fetch` only, override `--skip-revocation-check`? Rec.: yes.
- **02.7** Weekly expiry reminder workflow in LevitateOS/releases? Rec.: yes.
- **02.8** Root key may sign releases, for recovery only, offline? Rec.: yes.
- **02.9** Refuse dirty trees, `--allow-dirty` recorded? Rec.: yes.
- **02.10** Serial exactly old + 1, `--allow-serial-gap`? Rec.: yes.
- **02.11** Remove release push rights from the shared `gh` login; publish with a scoped token? Rec.: yes. The owner's part is done; `release publish` using the scoped token is work.
- **02.12** Revoke `2026-11` only on a sign of a leak or at 1.0 end of support? Rec.: yes.
- **02.13** Override `--trust-revoked-key NAME`? Rec.: yes.

### 03 Security update process
- **03.1** Monthly release per OS plus out-of-band for KEV, Critical, end of life? Rec.: yes.
- **03.2** Support: latest release only; Fedora N+1 in 8 weeks; Alpine stable in 2 weeks; `SUPPORT_END`? Rec.: yes. Flag: sets 02.2 and 09.7.
- **03.3** AcornOS serial 2 goes straight to Alpine v3.25? Rec.: yes. Flag: needs 05's minimal pin mirror.
- **03.4** LevitateOS keeps the `latest` kernel line; `build release` refuses an end-of-life line? Rec.: keep.
- **03.5** Daily scheduled watch workflow on GitHub? Rec.: yes.
- **03.7** Base-move library check from a first-boot job, warning only? Rec.: yes.
- **03.8** Fix times published as targets? Rec.: targets.
- **03.9** Do not hold security releases for B3/B5? Rec.: do not hold. Same as 04.12.
- **03.10** → X1.
- **03.11** Serial 1 stays in the update test set until the first base move after v3.25 / Fedora 46? Rec.: yes.

### 04 Source and licence compliance
- **04.1** Source store in a new public repo `LevitateOS/sources`? Rec.: yes. Flag: was a conflict with 05.1; settled, both on GitHub.
- **04.2** Mirror all sources and share the store with 05? Rec.: yes. Flag: 05.1; settled as one local store and one host, two repositories.
- **04.3** Collect sources in every build, `--no-sources` for local builds? Rec.: yes.
- **04.4** Busybox 1.37.x with musl from source, one binary for both OSes? Rec.: yes.
- **04.5** AcornOS licence files from the source bundles? Rec.: yes.
- **04.6** Gate overrides written into the signed notes? Rec.: yes.
- **04.7** Mirror is the main route, written offer second? Rec.: yes.
- **04.8** Include Recipe's Rocky runtime images, listed from the image manifests? Rec.: yes.
- **04.9** Backfill 1.0 with `SOURCES-MIRROR.txt` (edits published pages; needs a yes to push)? Rec.: yes.
- **04.10** In-repo notice generator `notices.rs`? Rec.: yes.
- **04.11** Licensing expert reviews the result? Rec.: yes; owner arranges who. The owner has arranged the reviewer.
- **04.12** Do not hold serial 2 or 1.1? Rec.: do not hold.
- **04.13** Withdraw the 1.0 ISO and `boot.tar.zst` once serial 2 is stable; ask busybox.net for the config first? Rec.: yes. Flag: 11.3 and 16.6 give way to it. busybox.net has been asked.

### 05 Durable pinned inputs
- **05.1** Mirror host: R2 behind `mirror.levitateos.org`? Rec.: R2. Flag: 04.1. **Settled otherwise:** GitHub release assets in `LevitateOS/mirror`, no R2.
- **05.2** Mirror tried after upstream? Rec.: after.
- **05.3** Allow list for catalog SOURCES; never codecs, steam, antigravity, muse, AI tools? Rec.: yes.
- **05.4** Daily HEAD check? Rec.: yes.
- **05.5** Publish refuses while the mirror is incomplete, `--skip-mirror-check`? Rec.: yes.
- **05.6** Antigravity from Google's signed repo if the build matches, else TOFU in ABOUT? Rec.: yes.
- **05.7** Accept that muse breaks when Meta retires a version? Rec.: accept.
- **05.8** Standalone Recipe uses the mirror by default? Rec.: yes.
- **05.9** Publish the 1.0 workaround once scenario 4 passes? Rec.: yes.
- **05.10** Never delete from the mirror? Rec.: never.
- **05.11** Copy `.artifacts/store/sha256` to a second disk now; first `mirror sync` after 05.1? Rec.: yes, now. The copy is done; the first `mirror sync` is work.
- **05.12** Owner tags the 1.0 build commits `levitateos-1.0`, `acornos-1.0`? Rec.: yes. Done.
- **05.13** Publish the late-update remedy in the next release notes? Rec.: yes.

### 06 Repo licences and trademark
- **06.1** desktop-apps and tui-root: MIT OR Apache-2.0? Rec.: yes.
- **06.2** recipes: MIT OR Apache-2.0, not 0BSD? Rec.: MIT OR Apache-2.0.
- **06.3** Per-file SPDX headers? Rec.: no.
- **06.5** Register the marks? Rec.: not now; search first.
- **06.6** Rename AcornOS if a live "Acorn" OS mark exists? Rec.: decide on the evidence, before 1.1.
- **06.7** → X1.

### 07 Recipe catalog trust
- **07.1** Separate catalog key pair (primary plus offline backup)? Rec.: yes. Flag: key handling from 02.
- **07.2** Maintainer seals locally, not CI? Rec.: yes.
- **07.3** Seal lifetime 90 days (freeze window up to 90 days), CI warns at 21? Rec.: yes.
- **07.4** Third-party sources need `--key` or `--unsigned`? Rec.: yes.
- **07.5** Protect `master` of recipes against force push and deletion, org 2FA? Rec.: yes. Done.
- **07.6** Refuse system-scope folders not owned by root, `--allow-unsafe-folder`? Rec.: yes.
- **07.7** Never offer or run an older version as an update; `--allow-older`? Rec.: yes.
- **07.8** GUI "Add a source" defaults to Only me? Rec.: yes.
- **07.9** Start sealing as soon as the Recipe side lands, before 1.1 is built? Rec.: yes.
- **07.10** Publish refuses a seal not on recipes master, `--allow-unpublished-seal`? Rec.: yes.
- **07.11** Shared recipe folders at `/var/lib/recipe/folders/NAME`? Rec.: yes.

### 08 Standalone Recipe
- **08.1** Own key `recipe-2026-12`, root key from 02 trusted for recovery? Rec.: yes. Flag: 02.
- **08.2** `install.sh` served from the website, CI checks it matches the signed release? Rec.: yes.
- **08.3** Sudoers: ask, default no; none without a terminal unless `RECIPE_SUDOERS_GROUP`? Rec.: yes.
- **08.4** rpm-ostree and transactional-update routes; tarball for other read-only hosts? Rec.: yes.
- **08.5** Native package signatures? Rec.: not now.
- **08.6** Signed dnf/apt/apk repositories? Rec.: no for now.
- **08.7** Verify with OpenSSL 3 or the installed Recipe; `RECIPE_INSTALL_UNVERIFIED=1` only when neither exists? Rec.: yes.
- **08.8** Expiry on `SHA256SUMS`? Rec.: none; refuse downgrades only.
- **08.10** `release recipe --publish` requires the nine scenarios, `--allow-untested`? Rec.: yes. Flag: 21.3.
- **08.11** Package removal deletes the marked sudoers rule? Rec.: yes.

### 09 Recipe root safety
- **09.1** `prepare-root` in the fork and upstream; overlay storage as an upstream issue first? Rec.: yes.
- **09.2** `NEEDS.work_max_bytes`, `--work-max-bytes`, default 16 GiB or measured peak? Rec.: yes.
- **09.3** Hosts without overlay or loop fall back with a notice? Rec.: yes.
- **09.4** Accept network per port and shared uid as 1.x non-boundaries? Rec.: yes.
- **09.5** Space check before staging, `--no-space-check`? Rec.: yes.
- **09.6** Undo before the commit point, finish after it? Rec.: yes.
- **09.7** Schema policy: migrate on read, two-release rule, back to the oldest supported release? Rec.: yes. Flag: 03.2.
- **09.8** Package symlinks checked with `openat2`; reader in K, writer in K+1? Rec.: yes.
- **09.9** Keep Recipe's and the user's bins first in PATH, add a notice? Rec.: yes.
- **09.10** Root-owned sealed inputs for every run? Rec.: yes.
- **09.11** Reserve work space at create, `--work-overcommit`? Rec.: yes.
- **09.12** Keep only `cache/prepared`, prune undeclared digests? Rec.: yes.

### 10 Guest and login
- **10.1** Guest off by default; installer asks once, default no? Rec.: yes. Flag: installer flow in 16.
- **10.2** Rule-order guard in reclogind, `guest_rules_check = off`? Rec.: yes.
- **10.3** Guest off after the update on 1.0 machines without `guest = on`, with a notes line? Rec.: yes.

### 11 Live media
- **11.1** Separate test initramfs; release `/init` has no injection code? Rec.: yes.
- **11.2** sshd not enabled on release media? Rec.: yes.
- **11.3** 1.0 ISOs: notice now, kept on GitHub marked superseded? Rec.: yes. Flag: gives way to 04.13; the notice stays until the withdrawal.
- **11.4** Terminus 16x32 at the next kernel bump, drop `video=` then? Rec.: yes. Flag: 03 kernel bump.
- **11.5** Keep `console=ttyS0` with root autologin? Rec.: keep.
- **11.6** Publish override `--allow-test-hooks`, recorded? Rec.: yes.
- **11.7** `install-ux --here` on a serial console? Rec.: yes.

### 12 UEFI boot chain and Secure Boot
- **12.1** Fedora's Microsoft-signed shim plus our CA through MokManager (phase 2)? Rec.: yes. Flag: 02 custody.
- **12.2** Same chain for AcornOS, shim as a pinned input? Rec.: yes. Flag: 05.
- **12.3** Write `Boot####` from Rust? Rec.: yes.
- **12.4** Loader to `EFI/<ID>/`, remove our 1.0 `EFI/systemd/` copy? Rec.: yes.
- **12.5** One shared `recboot` in the base with `recboot-refresh` in both modes? Rec.: yes.
- **12.6** Private ESP (`umask=0077`); `recboot refresh` rewrites a mutable 1.0 fstab line once? Rec.: yes. A/B needs X1.
- **12.7** One signed UKI without `.cmdline` in phase 2? Rec.: yes, with 12.13.
- **12.8** Keep publishing `boot.tar.zst` for 1.0 updaters? Rec.: yes.
- **12.9** BIOS boot? Rec.: defer; "UEFI only" in all docs.
- **12.10** Second firmware entry for the previous loader? Rec.: yes.
- **12.11** CA 15 years offline, signing cert 2 years? Rec.: yes.
- **12.12** → X1.
- **12.13** Carry the kernel lockdown-under-Secure-Boot patch? Rec.: yes in phase 2. Flag: 19.6.

### 13 Disk encryption
- **13.1** A/B: encrypt both roots and `/var`? Rec.: yes.
- **13.2** TUI asks with "encrypt" preselected; `recpart` only with `--encrypt`? Rec.: yes.
- **13.3** Generate a recovery key, shown once? Rec.: yes.
- **13.4** TPM2 unlock after 12? Rec.: after 12.
- **13.5** `recab passphrase` on A/B; `luksChangeKey --key-slot 0` documented for mutable? Rec.: yes.
- **13.6** 1.0 systems: documented reinstall only? Rec.: yes.
- **13.7** Allow discards? Rec.: allowed.
- **13.8** Bundled keymaps at the unlock prompt with a US retry? Rec.: yes.
- **13.9** Refuse encrypted extra partitions in manual layouts? Rec.: yes.
- **13.10** Disk key replacement by documented procedure only? Rec.: yes.
- **13.11** → X1.

### 14 A/B rollback
- **14.1** Trial option on non-default entries, not boot counting? Rec.: the option.
- **14.2** New failure: hold the default back and stay running? Rec.: yes.
- **14.3** One override `recab keep`? Rec.: yes.
- **14.4** `boot-other --unchecked`; hand changes are a note? Rec.: yes.
- **14.5** Recipe obeys the same rule as copy? Rec.: yes.
- **14.6** Defer a hardware watchdog; document REQ-6? Rec.: defer. Same as 25.11.
- **14.7** One status schema bump (12) shared with 01? Rec.: yes. Flag: 01.
- **14.8** Fold RAB-11 in? Rec.: yes. Flag: 12.
- **14.9** → X1.
- **14.10** An unreadable failed-services list holds the default back? Rec.: yes.

### 15 Mutable updates and the Updater
- **15.1** Finish an interrupted file commit in the installed initramfs? Rec.: yes. Flag: 09 journal.
- **15.2** Only the file journal is finished at boot? Rec.: yes.
- **15.3** Refuse below 30 % on battery, `--on-battery`? Rec.: yes.
- **15.4** Daily job's network part as `nobody`? Rec.: yes.
- **15.5** AcornOS hourly job with 20-hour gate, `notify-user --watch`? Rec.: yes.
- **15.6** Medium check in recstrap and recsetup, `--skip-medium-check`? Rec.: yes.
- **15.7** Delete the cache after success? Rec.: yes.
- **15.8** Updater story mode and keyboard-driven VM scenarios? Rec.: yes.
- **15.9** One-root warning always on the Before page? Rec.: yes.
- **15.10** First 1.0 mutable update: notes guidance plus 1.1 medium rescue? Rec.: yes. Flag: 03 bridge.
- **15.11** → X1.
- **15.12** `apply-release --repair-base` for a cut 1.0 update? Rec.: yes.
- **15.13** Medium rescue finishes base and boot entry only? Rec.: yes.

### 16 Installer flow
- **16.1** Boot step: phase 1 command on the Done page, then a fourth app `boot-setup`? Rec.: yes.
- **16.2** Root B equal to root A? Rec.: equal. Flag: 17.1.
- **16.3** Override `--slot-b-erase <PARTUUID>`? Rec.: yes.
- **16.4** Changed answers after an interruption: replace, passwords always run, residue refused? Rec.: yes.
- **16.5** `list-disks` hides loops, marks the medium? Rec.: yes.
- **16.6** Website warning now; withdraw 1.0 media from the download page later? Rec.: yes. Flag: gives way to 04.13; the withdrawal happens once 1.1 is on `stable`.
- **16.7** `boot-setup` has the Services page? Rec.: yes.
- **16.8** Overrides `--keep-earlier`, `--boot-unfinished`, `disk-plan --all`? Rec.: yes.

### 17 Disk sizing, swap, TRIM
- **17.1** Root size 2 × installed, at least 10 % of disk, at most 32 GiB? Rec.: yes.
- **17.2** Minimum 1.25 × installed + 1 GiB, `--allow-small-root`? Rec.: yes.
- **17.3** zram by default, `min(RAM, 8 GiB)`, no disk swap? Rec.: yes.
- **17.4** `rec.zram=off` kernel parameter? Rec.: yes.
- **17.5** Weekly fstrim plus recab trims the other root? Rec.: yes. Needs X1.
- **17.6** recab refuses a copy or update that will not fit, `--ignore-space`? Rec.: yes. Needs X1.
- **17.7** Published requirement "32 GB"? Rec.: yes.
- **17.8** → X1.
- **17.9** Measure the default set by producing it at build time? Rec.: yes.

### 18 Hardware
- **18.1** Microcode in the live initramfs too? Rec.: yes.
- **18.2** Microcode required at build, `--no-microcode`? Rec.: yes.
- **18.3** `printer-drivers` by default on both desktops? Rec.: yes.
- **18.4** Compile ipp-usb for AcornOS? Rec.: yes.
- **18.5** Firmware install button in the apps? Rec.: yes.
- **18.6** fwupd report upload off? Rec.: off.
- **18.7** UEFI capsule updates? Rec.: yes. Flag: 12 signs `fwupdx64.efi`.
- **18.8** Firmware desktop notification? Rec.: not now.
- **18.9** `eudev-hwids` in the AcornOS base? Rec.: yes.
- **18.10** Delete LevitateOS raw microcode files after the builder reads them? Rec.: yes.

### 19 Kernel and MAC
- **19.1** AcornOS: no MAC in 1.x, SELinux compiled out? Rec.: yes.
- **19.2** SELinux permissive in release N, enforcing from N+1? Rec.: yes.
- **19.3** Live media boot with `selinux=0`? Rec.: yes.
- **19.4** reclogin in `xdm_t`; recab, recupdate, Recipe unconfined? Rec.: yes.
- **19.5** Guest as `xguest_u` in N+1? Rec.: yes. Flag: 10.
- **19.6** No lockdown without Secure Boot; `lockdown=integrity` opt-in? Rec.: yes. Flag: 12.13.
- **19.7** Delete each kernel's module signing key after upload? Rec.: yes. Flag: 26.6.
- **19.8** `semanage`, `audit2allow` in an optional recipe? Rec.: yes.
- **19.9** `module.sig_enforce` on by default, not `MODULE_SIG_FORCE`? Rec.: yes.
- **19.10** SELinux store in `/etc/selinux`, rebuilt after collisions? Rec.: yes.
- **19.11** `kexec_load_disabled=1` under the same override? Rec.: yes.

### 20 Languages and accessibility
- **20.1** Ship `glibc-all-langpacks` (~230 MB per root)? Rec.: yes.
- **20.2** fcitx5 as a group, on automatically for zh, ja, ko? Rec.: yes.
- **20.3** Build the catalog mechanism; ship languages with a reviewer only? Rec.: yes.
- **20.4** CLI and "Copy for agent" stay English? Rec.: yes.
- **20.5** Build espeakup on AcornOS? Rec.: yes.
- **20.6** Self-voicing greeter, Super+Alt+S, large text, contrast? Rec.: yes. Flag: 10.
- **20.7** Greeter follows `LC_MESSAGES`, else `LANG`? Rec.: yes.
- **20.8** Accessible boot entry second, `beep yes`? Rec.: yes. Flag: 11.
- **20.9** → X1.
- **20.10** On desktops, `speech` does not enable espeakup? Rec.: yes.

### 21 Testing and CI
- **21.1** Nightly gate as a user timer in a separate worktree? Rec.: yes.
- **21.2** Nightly when `main` moved, capped at 7 h; release level before publish and Saturdays? Rec.: yes.
- **21.3** Publish refuses without a gate pass, `--allow-missing-hardware`? Rec.: yes. Flag: 08.10.
- **21.4** Two laptops (Intel, AMD) for full releases, one for relocks; owner names them? Rec.: yes. Done: the owner named them.
- **21.6** `cargo deny` advisories on push and nightly? Rec.: yes.
- **21.7** Actions pinned by SHA, enforced by `cargo xtask check`? Rec.: yes.
- **21.8** Keep Steam and codecs with a "not yet run on hardware" sentence? Rec.: yes.
- **21.9** Hardware collector in the images? Rec.: no.
- **21.10** Ledger in `testing/verification/`, committed by hand? Rec.: yes.
- **21.11** desktop-apps CI on Fedora 44 and Alpine 3.24? Rec.: yes.
- **21.12** Run-only polkit rule in `apps-real`? Rec.: yes.
- **21.13** Publish the release folder the gate built? Rec.: yes.
- **21.14** Test suites on push? Rec.: no.

### 22 Qt apps and privileged processes
- **22.1** Explicit `--stop-on-stdin-close` flag? Rec.: yes.
- **22.2** Stop buttons for `recab copy` and `update`? Rec.: yes. Needs X1 on 1.0.
- **22.3** Bump schema only on breaking change, exact match? Rec.: yes.
- **22.4** 60 s local reads, 300 s upstream, no timer during pkexec? Rec.: yes.
- **22.5** Window waits through a no-stop part? Rec.: yes.
- **22.6** Updater path and Stop in scope? Rec.: yes. Flag: 15.
- **22.7** No re-attach after a restart in 1.x? Rec.: accept.
- **22.8** → X1.
- **22.9** Recdirstat always passes the flag, names the step on refusal? Rec.: yes.
- **22.10** Pin `KillUserProcesses=no` on both OSes? Rec.: yes.

### 23 Recdirstat
- **23.1** Rule-made "check first" findings start unticked? Rec.: yes.
- **23.2** Hand-over as prose plus one JSON block? Rec.: yes.
- **23.3** Staleness from 01's `other.json`? Rec.: yes. Flag: 01.2.
- **23.4** Rename everything to `recdirstat`, one-time data move? Rec.: yes.
- **23.5** Drop `compare;root;` keywords? Rec.: drop.
- **23.6** Pins check: CI warning, release error, `--allow-stale-pins`? Rec.: yes.
- **23.7** No separate tarball signature? Rec.: yes. Flag: 02.
- **23.8** → X1.

### 24 recab contract
- **24.1** recab contract check in `cargo xtask check`? Rec.: yes.
- **24.2** Rule line in `tools/recab/CLAUDE.md`? Rec.: yes.
- **24.3** Fixed paths for `recupdate` and `recipe`? Rec.: no.
- **24.4** Remove recupdate's `RECUPDATE_RECIPE_BIN` too? Rec.: yes.
- **24.5** → X1.

### 25 Docs and website
- **25.1** Release notes as shared JSON, "tested" from run manifests? Rec.: yes.
- **25.2** Dated "Known issues found after release" block? Rec.: yes.
- **25.3** Daily check stays on, disclosed, `check = off` switch? Rec.: yes. Flag: 15.
- **25.4** PVR on LevitateOS and recipe, plus `security@levitateos.org`? Rec.: both. E-mail done; PVR is off as of 2026-12-07 and stays open (see "Owner actions").
- **25.5** Serve the shippibility badge from levitateos.org? Rec.: yes.
- **25.6** Keep `/etc/alpine-release`, no `ID_LIKE`? Rec.: yes.
- **25.7** AcornOS `HOME_URL` = `/acorn/`? Rec.: yes.
- **25.8** `SUPPORT_URL` and `BUG_REPORT_URL` values? Rec.: yes.
- **25.9** Drop the "Done" column in recipe-catalog section 5? Rec.: drop.
- **25.10** Replace the 1.0 release bodies after 25.1 is built? Rec.: yes.
- **25.11** Reword ACO-17 now, defer the watchdog? Rec.: yes. Same as 14.6.
- **25.12** Privacy-host step in `cargo xtask check`? Rec.: yes.
- **25.13** Delete the old "Boot to shell" release? Rec.: delete. Done: the owner handled it.
- **25.14** Drop the Firefox homepage policy, keep the bookmark? Rec.: drop.
- **25.15** → X1.

### 26 Catalog gaps
- **26.1** PDF viewer, image viewer, media player default; mail and office optional? Rec.: yes.
- **26.2** AcornOS PDF viewer? Rec.: Papers.
- **26.3** LibreOffice optional on AcornOS only? Rec.: yes.
- **26.4** Leave package groups out of the public index? Rec.: yes. Flag: 07.
- **26.5** NVIDIA text next release; driver after 19's signing work? Rec.: yes. Flag: 19.
- **26.6** Build NVIDIA's open module in `kernel publish`, sign with the throw-away key? Rec.: yes. Flag: 19.7.
- **26.7** Turing and newer only? Rec.: yes.
- **26.8** AcornOS: no proprietary driver, add NVK? Rec.: yes.
- **26.10** `PI_SELF_UPDATE_COMMAND='recipe update pi'`? Rec.: yes.
- **26.11** `--color` or `FORCE_COLOR`? Rec.: no.
- **26.12** Thunderbird fixes only through releases, on 03's watch list? Rec.: accept. Flag: 03.5.
- **26.13** Worker narration stays plain? Rec.: accept.

### 27 User data backup
- **27.1** Engine? Rec.: restic.
- **27.2** A `backup` system recipe pulled in by `rec-apps`? Rec.: yes.
- **27.3** Six-word passphrase shown once, plus a recovery sheet? Rec.: yes.
- **27.4** Daily session autostart agent? Rec.: yes.
- **27.5** Same-disk backups allowed with a warning, never default? Rec.: yes.
- **27.5b** Root-owned ext4 target: refuse with `--format` and the `install -d` line? Rec.: yes.
- **27.6** Default excludes (caches, Trash, `~/Restored`, Steam games)? Rec.: yes.
- **27.7** Fourth app "Backup" in phase 2? Rec.: yes.
- **27.8** System settings backup after 01? Rec.: defer. Flag: 01.
- **27.9** Installer probe of existing homes in phase 3? Rec.: yes. Flag: 16.
- **27.10** btrfs snapshots? Rec.: no for 1.x.
- **27.11** Refuse whole-home restore in a desktop session, `--even-in-session`? Rec.: yes.
- **27.12** Headless timer and periodic script, both off? Rec.: yes.

## Owner actions

The owner did all of these before 2026-12-07, except item 3, which is still open. Where a step leaves work for code, it is named.

1. Release key backed up offline (02 Step 0).
2. Scoped publish token made; the shared login's release rights removed (02.11). Work: `release publish` uses the scoped token.
3. **Still open, not done:** private vulnerability reporting on LevitateOS/LevitateOS and LevitateOS/recipe (25.4). It is off as of 2026-12-07: `gh api repos/LevitateOS/LevitateOS/private-vulnerability-reporting` reports `{"enabled":false}`. Enable it with `gh api -X PUT repos/LevitateOS/LevitateOS/private-vulnerability-reporting -F enabled=true` and `gh api -X PUT repos/LevitateOS/recipe/private-vulnerability-reporting -F enabled=true`.
4. `security@levitateos.org` set up (25.4).
5. Trademark search done (06, part C). 06.6 follows its result.
6. `master` of LevitateOS/recipes protected; org 2FA required (07.5).
7. Builder store `.artifacts/store/sha256` copied to a second disk (05.11). Work: the first `mirror sync` to `LevitateOS/mirror`.
8. 1.0 build commits tagged `levitateos-1.0` and `acornos-1.0` (05.12). Work: `release publish` records and tags the commit from now on.
9. Licensing reviewer arranged (04.11). Work: hand them the offer text, the `SOURCES.txt` layout and one AcornOS `INDEX.txt` once built.
10. busybox.net asked for the 1.35.0 x86_64-musl build config (04).
11. The two test laptops named, one Intel and one AMD (21.4).
12. The old "Boot to shell" v.0.1.0-alpha release handled (25.13).

Still open from the old list: **publish the 1.0 notices** (the guest `guest = off` notice from 10, the `BOOT_INJECT` notice from 11, the root B `lsblk` warning from 16, the A/B `/etc` limit from 01.7), and **private vulnerability reporting** (item 3 above). The notices' text is work; pushing the website and release-page edits needs a yes; the PVR switch is a one-command owner action.

## Order of work

Each note's Dependencies section gives the edges below. Topics in the same wave can run in parallel. Within a wave, the first named items feed the later ones.

**Before wave 1.** Done: the owner's steps other than PVR (item 3 above is still open), X1 (route (a)) and the two conflicts (04.1/05.1, 04.13/11.3/16.6).

**Wave 1: the blockers, all in parallel.**
- **02** release key: the signer, offline flow, revocation and channel rules. 1.1 must still be signed by `2026-11`.
- **03** phase 1: runbook, the tools in the base (X1), the `update` scenario from serial 1, the base-move check, the AcornOS v3.25 relock. Gated by the trust-path check (02), and by a minimal pin mirror for the AcornOS group pins (from 05).
- **04** source store, collection, busybox from source, notices. Lands its `release.rs` changes with 02's.
- **01** per-machine state. Needs X1. Ships in the release 02 and 03 produce. Build `other.json`, `other-check` and the lock together with 14.

Alongside wave 1, with no dependencies: **24** (small; gives 01, 12, 13, 14 and 17 one contract to amend, so do it early), **05** (needs only 05.1; its minimal mirror gates 03), **06**, **11**, **16**, and the text parts of **25**.

**Wave 2: after wave 1's pieces they name.**
- **14** after 01 §7 (shared schema 12, shared lock).
- **12** phase 1 (with 16's `recab init` changes and 14's `recab started` changes in one pass).
- **08** after 02's key tool.
- **09** after 03's release path; its tests need 21's REC-13 part.
- **10**, **13**, **17** after 03's update path (13's recab parts and 17's recab parts need X1).
- **21** parts 2 and 4 first (they close LEV-17's publish hole), then part 3.
- **20** parts that need no X1 (locales, input methods, console speech).

**Wave 3.**
- **15** after 09 (journal), 03, 11 and 02. Lands `check.rs` and `notify.rs` with 02's changes.
- **07** after 02 (keys), 03 (update path) and 08 (standalone).
- **19** after 03 and 14.
- **22** after 09, 14 and 15.
- **18** after 04, 05 and 03's v3.25 relock.
- **21** parts 1, 5, 6.

**Wave 4.**
- **23** after 01 and 22.
- **26** after 19, 12, 04, 05 and 15.
- **27** after 07 and 05 (phase 1); phase 3 with 16.
- **12** phase 2 after 02 and 05; then **13.4** (TPM2) after 12 phase 2.
- **03** phases 2 and 3 (support policy, watch, `release prepare`).

## Still open after revision

What each topic leaves only partly solved, and what the release notes must say meanwhile. "First update" means the update from 1.0 to the first release that carries the fix; it always runs 1.0 code.

- **01.** Needs X1, or nothing reaches 1.0 A/B. The 1.0 previous root keeps a read-only `/etc` and accepts the passwords of the update day. fstab sharing waits for a boot test. Notes: A/B `/etc` edits go through the other root; do not run `recab update` twice before restarting; after going back to 1.0, pick only entries without "shipped settings".
- **02.** A 1.0 machine trusts only `2026-11` until it applies 1.1; a leak before then needs a reinstall. A fake passphrase prompt stays possible until a hardware token. Notes and SECURITY.md: both facts, the cut-off date, and the bridge command.
- **03.** Whether the 1.0 tools can do the first update is unknown until the `update` scenario runs. AcornOS 1.0 may miss notices (crond, no catch-up). Notes: the bridge procedure or the reinstall, whichever the scenario shows; "Check for updates" on AcornOS.
- **04.** The 1.0 busybox config is not held. The Rocky images may make it XL. The licensing reviewer reviews the built result. Notes: point at `SOURCES-MIRROR.txt`; say the 1.0 busybox config is not held.
- **05.** The 1.0 Recipe has no mirror; a late first update can fail on dead pins. The workaround is CLI only. muse and antigravity stay TOFU. Notes: the workaround commands and the late-update remedy.
- **06.** The trademark search is done; 06.6 is decided on its result, and a rename would be XL. The `--help` licence line in `recab-gui` and `updater-gui` needs X1. Notes: where the licences now are; the website licences page meanwhile.
- **07.** A server attacker can hold clients on an old seal for up to the seal lifetime. AcornOS waits for its update path; standalone users re-run the installer. Notes: say both; a 1.0 fallback root shows a keyed source file as unreadable.
- **08.** 0.2.0 has no update command. No native package signatures; first install without OpenSSL needs the override. Notes and website: re-run the installer.
- **09.** The first update has no journal. Per-port network and shared uid are accepted non-boundaries. Hosts without overlay run uncapped. Notes: run the update on mains power; if cut off, run `recupdate apply` again.
- **10.** A rule added during a running guest session is not caught (needs root). Kiosks lose the guest after the update. Notes now: the `guest = off` security notice. Next release: the one-line guest-off note.
- **11.** The 1.0 ISOs keep the `BOOT_INJECT` hook until they are withdrawn after 1.1 is on `stable` (04.13). A 1.0 install may lack `/run/sshd`. Notes and download page: the hook notice; the `/run/sshd` line if the scenario shows it is needed.
- **12.** BIOS half of OS-05 deferred (12.9). LEV-07 only with phase 2, after 02 and 05. On A/B, RAB-11, RAB-14 and the private ESP need X1. A Windows fallback already overwritten cannot be restored automatically. Notes: "UEFI only", "Secure Boot not supported", the `bcdboot` command.
- **13.** 1.0 systems are not encrypted by an update; it takes a reinstall. TPM2 waits for 12. Extra encrypted partitions are refused. Notes: disk encryption is not in 1.0; the reinstall and home-restore commands.
- **14.** RAB-02 on the first hop is unprotected. No watchdog for hangs before the initramfs (14.6). A headless machine whose new failure is its network stays unreachable. Notes: "If the first start stops at an emergency shell, switch off and on."
- **15.** The first update runs 1.0 code; the boot-time finish protects only from 1.1 on. The Updater fixes need X1. Notes: plug in, keep 6 GiB free, do not switch off, rerun `recupdate apply`, use the 1.1 medium rescue.
- **16.** 1.0 ISOs keep the old guide and tools until they are withdrawn after 1.1 is on `stable` (04.13). Website now: check root B with `lsblk` before the boot step.
- **17.** Disks under ~45 GiB cannot install 1.0 without the workaround. recab's space check and trim need X1. AcornOS waits for its update path. Notes and download page: the `--root-a-size-mb` workaround; manual zram lines for AcornOS.
- **18.** 1.0 has no microcode until it updates. LevitateOS firmware updates and printer drivers need a manual group install. Notes: the `chmod 4755` lock-screen fix; `recipe --system install firmware-updates` and `printer-drivers`.
- **19.** AcornOS has no MAC in 1.x. SELinux is permissive in its first release. No lockdown without Secure Boot. Notes: say all three.
- **20.** Recab app and Updater stay English on 1.0 until X1. Languages ship only where a reviewer exists; guide stays English; right-to-left deferred. Notes: the languages that are reviewed; the other-root route for system settings on A/B.
- **21.** OS-17 and REC-13 "on push" are met nightly, not per push (21.14). Hardware coverage rests on two owner laptops. Steam and codecs not yet run on real hardware. Recipe text and website: "not yet run on real hardware".
- **22.** The 1.0 apps run the first update with the old behaviour. No app can re-attach to a running change (22.7). A `rec-apps` ahead of the base gets an unknown-flag error. Notes: keep the window open during the first update; the manual line if X1 goes route (b).
- **23.** On 1.0 installs Recdirstat shows only rows 3 and 4 until 01 and X1 reach them. A rare in-source CMake leftover can still be marked sure. The rename drops pinned launchers. Notes: pin Recdirstat again; full staleness needs X1 or a reinstall.
- **24.** The 1.0 recab keeps the stand-in overrides until X1. Notes: unset `RECAB_RECIPE_BIN` and `RECAB_RECUPDATE_BIN` before `recab update`.
- **25.** The Recab app's "automatic checks are off" line and the ACO-17 trial-entry change never reach 1.0 A/B without X1. Notes and docs: the dated known-issues block; how to turn off the daily check on 1.0.
- **26.** Updated machines do not get new default apps by themselves. NVIDIA driver waits for 19. AcornOS gets no proprietary NVIDIA driver. Notes: `sudo recipe install okular gwenview haruna`; the NVIDIA B0 text.
- **27.** The stop-gap backup is not encrypted. Live SQLite files can be copied half-written. The Recab app and Updater status line reaches new installs only. System settings backup waits for 01. Docs: the `rclone` stop-gap and its limits.

## Coverage

Checked by script on 2026-12-07. The script takes every finding ID from the first column of the audit's tables and every ID on each note's "Findings covered" line, then compares the two sets.

- Audit table IDs: 173. Distinct IDs named in the notes: 173.
- Missing from every note: none.
- Named in a note but not in the audit: none.
- Every note has exactly one "Findings covered" line.
- Named in two notes: **RDS-02** only, on purpose. 06 covers its licence half; 21 covers its CI half.
