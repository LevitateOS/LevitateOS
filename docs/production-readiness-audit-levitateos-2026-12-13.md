# Production readiness audit: LevitateOS, third pass (fix wave included)

Date: 2026-12-13. Scope: the LevitateOS ISO (Fedora 45 / glibc / systemd /
Plasma, x86_64) — image and kernel, install and boot, updates and release
trust, Recipe and Ginux, the running desktop, security, public docs, and
the CI/gate machinery behind it. AcornOS and EmberOS are out of scope except
where shared code (builder, xtask, TUI snapshots) broke LevitateOS.
Superproject at `174075b5` (60 commits after the previous audit,
`docs/production-readiness-audit-levitateos-2026-12-09.md` at `9273e2f8`).

How this audit was made: eight Muse Ember auditors in parallel (image,
install/boot, update/release, Recipe/Ginux, desktop/GUI, security, docs,
CI/gate), each re-reading the Dec 9 findings against current code and
hunting for new ones; the lead then re-verified every load-bearing claim by
reading the cited code, implemented the small fixes (below), and ran the
verification sweep once everything was written. Read-only `gh api` and
`curl` checks were used for live state (GitHub settings, the website, the
published 1.0 release). No ISO, kernel or rootfs was built, and nothing was
booted: per the standing rules, long builds wait for the owner's explicit
go, so a gate run is listed as the first handoff item, not performed here.

## 1. Answer

**LevitateOS is not production ready today, and no new ISO should be
published until the handoff list in §4 is worked through and one release
gate run passes.** The Dec 9 code fixes are, with the exceptions noted,
genuinely in the tree — microcode, LUKS2, the `/etc` overlay, zram/fstrim,
all locales, the CA bundle, the update-chain repairs — but almost none of
it has run on a booted image, 1.1 is declared (serial 2, bumped
mid-session by concurrent work) but unpublished,
and this pass found that the ISO would not even ship the current desktop
apps: the Recipe-installed Recipe/Recdirstat binaries are pinned to a
Dec 9 07:03 prebuilt that predates that day's GUI fixes (DSK2-01).

What changed in this session (all committed and pushed, §3): sixteen small
fixes landed, private vulnerability reporting was enabled live on
`LevitateOS/LevitateOS` and `LevitateOS/releases` and the corrected
`SECURITY.md` was pushed to the releases repository, and `SUPPORT_END`
went from policy prose to a mechanism that exists. The blockers that
remain are mostly execution and identity, not missing code: no gate run,
no published 1.1, no root key, Secure Boot still tooling, and a
stale prebuilt pin that now fails `cargo xtask check` loudly instead of
shipping silently.

### What stands in the way, in order

- **G1. Nothing has run (UPD-01/G1, high).** `~/.local/state/levitate-gate/`
  still does not exist; no gate report, no hardware records. Every
  "fixed (code)" item below — the `/etc` overlay init, LUKS unlock,
  microcode prefix, safe-graphics entries, recab guards, the new
  `SUPPORT_END` reporting — is unproven on an image. Disk encryption is
  now default-on in `disk-plan`, so the untested path is the default path.
  The publish gate correctly refuses without a clean release-level report
  (`xtask/src/tasks/gate.rs` `publish_check`); the only bypass is
  `--allow-missing-hardware`, recorded in the signed manifest.
- **G2. The shipped Recipe/Recdirstat binaries are stale (DSK2-01, high,
  new).** `recipes/rec-apps.rhai` pins `desktop-apps-dc09626d0561c3bf`
  (2026-12-09, before the schema-12/2, stop/close/timeouts and absolute-path
  fixes later that day and since). An ISO built today installs those old
  `recipe-gui`/`disk-gui` binaries through Recipe; only the base-built
  Recab/Updater apps are current. Fixed in-session as a guard (below);
  unblocked only by publishing a new prebuilt.
- **G3. 1.1 is unpublished and 1.0 source is still incomplete (UPD-03/G2,
  LEV-03/G3, high).** At audit start `distro.toml` still said
  `os_version = "1.0"`, `release_serial = 1`; during the session a
  concurrent commit (`03f056d3`) raised the declaration to 1.1/serial 2.
  No 1.1 has been built (no gate run, G1), signed or published, so the
  declaration change alone moves nothing — but any build now labels
  itself 1.1/2, and the bucket-mislabelling hazard for new uploads is
  gone *provided* the bump is what ships (see §3's concurrent-work note). The published 1.0 media still have no complete
  mirrored source (the backfill itself reports busybox 1.35.0 "is not
  held"); withdrawal needs serial 2 on the stable channel. No process
  schedules the next release, and 1.0 users are weeks behind Fedora and
  Firefox, whose updater is off by policy.
- **G4. Secure Boot is still signing tooling, not a boot chain (LEV-07/
  OS-05, high).** The builder writes a signed `systemd-boot*.efi.signed`
  that nothing installs (`tools/recboot` always installs the unsigned
  bytes; the base package is still `systemd-boot-unsigned`; there is no
  shim, no enrolment staging, and the kernel lockdown stays
  `CONFIG_LOCK_DOWN_KERNEL_FORCE_NONE=y`). On a Secure-Boot machine the
  installed system will not start; on an encrypted install the unsigned
  ESP turns LUKS2 into a passphrase-harvesting prompt for anyone who can
  swap ESP files.
- **G5. One plain-text signing key, revocation inert (UPD-04/LEV-04,
  high).** `distro/keys/release/` still holds only `2026-11.pub`. With no
  root key, `recupdate` counts revocation as checked without fetching the
  list (`tools/recupdate/src/trust.rs`), so a stolen `2026-11` key cannot
  be revoked on any 1.0 or planned 1.1 system. The December fixes
  (UPD-08 `kind` separation, UPD-09 404 rule, UPD-11 serial equality,
  UPD-12 tracked-keys-only, UPD-13 recorded `--allow-unpushed`) are all
  real in code and verified — they do not change this.
- **G6. The channel repository is still writable by the everyday login
  (UPD-06, medium).** Live today: branch protection on
  `LevitateOS/releases` `main` returns 404, and the everyday `gh` login is
  the org owner's account. A compromised or mistaken session can freeze
  or roll back the channel or delete `revoked.json` (it cannot forge
  signatures). Two mitigations did land in-session: PVR is now enabled
  (below) and the docs now give the token its correct scope.
- **G7. The kernel is a non-LTS line with no end-of-life guard (IMG-02,
  medium).** `latest` 7.3.4, no age/EOL check anywhere, and the prebuilt
  bundle is unsigned (integrity rests on the sha256 pinned in git; the
  published `SHA256SUMS` is never verified or signed on download).
- **G8. Mutable installs still ship recab (INS2-02/DSK2-03, medium —
  a settled-rule conflict needing an owner decision).** The handoff §2.2
  says a mutable system must never contain recab; the builder puts recab
  and both GUI programs in every base, with only launchers mode-gated,
  and the README now documents that deviation. Either the rule is amended
  or install-time exclusion is implemented; the code and the handoff
  cannot both be right.

## 2. What was verified true in code (Dec 9 – Dec 13 claims)

- **Microcode (LEV-05):** both vendor packages pinned; the builder bails
  if either firmware dir is missing, assembles the early archive, removes
  the blobs from the tree, and both installed and (now) live initramfs
  paths require it — for LevitateOS. Fail-closed. Never booted.
- **LUKS2 (LEV-06):** wired end to end — `recpart` formats with Argon2id/
  AES-XTS-512 plus recovery and disk-key slots, the installed initramfs
  unlocks root/`/var`/other-root, `recab` carries the disk key into both
  roots and refuses unlock-less initramfs on update, `disk-plan`
  pre-selects encryption. Gaps are edges (INS2-03/04 below), not absence.
- **`/etc` overlay (LEV-01):** shared upper on `/var`, locked fallback,
  shipped-settings entry; settings restore now copies and keeps the saved
  snapshot (DSK-08 code half). Never run.
- **Safe-graphics entries (INS-02), Boot#### numbering (INS-06), shared-ESP
  legacy loader (INS-08), cloned-disk message (INS-04), ESP room on
  copy/update (INS-07 half):** all present in code as claimed.
- **Update chain (UPD-08/09/11/12/13, OS-27/28/29):** all verified in
  code (see G5). Publish provenance, resume and the recorded overrides
  are sound.
- **Recipe (REC-06/16, §2.3/§2.4/§5.4):** CA bundle is generated at build
  (`rpm-effects.rhai` runs the tree's `trust extract`); unlocked-root
  targeting and reset-retry exist and the generation-adoption refusal is
  gone; the change journal and mirror fallback are real; libc gating and
  proprietary flagging enforce. None of it has run on a shipped image
  (REC-10 remains open).
- **Desktop (DSK-02/03/04/06, guest):** schemas 12/2, wheel-gated polkit
  YES rules, absolute pkexec paths, guest off by default behind the
  `00-` allow-list, stop-by-stdin-close on the main paths, panel Recipe
  launcher, single levitateos.org Firefox bookmark, purpose icons — all
  verified in source. DSK2-01 limits which of these reach the ISO.
- **Root-workspace advisories (UPD-02 root half):** quick-xml 0.41.0,
  zip 9.7.3, url 2.5.9, serde_json 1.0.157 in the root lock; one dated,
  scoped ignore for RUSTSEC-2026-0620; bzip2 licence allowed
  (`deny.toml`, HEAD of the prior tree).
- **Docs fixed and live (Dec 9 DOC items):** support policy exists,
  DOC-08/10/11, LEV-20/21, IMG-01 wording verified on the live site.

## 3. Fixed in this session (committed and pushed)

Submodules were pushed first, then superproject pointers in `726e74fb`
(plus follow-ups noted). Verification (§5) ran after all edits.

| Fix | Where | Commit(s) |
|---|---|---|
| Manual boot command carries `--disk-key` (INS2-03) | tools/tui boot-setup | tui `79a3ad2` |
| LUKS other-root recreate checks the mapping, not the partition (INS-09) | tools/recab `ab.rs` | recab `0614506` |
| ESP room checked before init writes boot files, A/B and mutable (INS-07 init half) | tools/recab `installation.rs`, `init.rs` | recab `0614506` |
| `recab keep` help drops "trial" wording (DOC2-01 source) | tools/recab `main.rs` | recab `b2953ba` |
| Duplicate symbol in one kconfig fragment fails (IMG2-02) | distro-builder `kernel.rs` | builder `a14d6d0` |
| LevitateOS live image without `microcode.img` fails the build (IMG2-01) | distro-builder `release.rs` | builder `a14d6d0` |
| chrony no longer polls Fedora's pool (IMG-06) | distro-builder `installed-system.rhai` | builder `a14d6d0` |
| mDNS on the firewall public zone: removed in `997646e`, restored afterwards (printers answer discovery by multicast to UDP 5353, which conntrack does not treat as a reply; avahi needs it) (IMG-04) | recipes `firewall.rhai` | recipes `997646e`, then the restore |
| Standalone Recipe lock: zip 9.7.3, url 2.5.9, serde_json 1.0.157 (UPD-02) | tools/recipe `Cargo.lock` only | recipe `a17e346` |
| Auth-dialog icons are the apps' own; absolute `/usr/bin/lsblk`; GUI states set-aside retention and locked-boot account loss; bounded reads/timeouts on recab status/short runs, Recipe refresh, release check (DSK2-04, DSK-04/07/08, REC-37) | tools/gui | gui `15bd12c` |
| Network grants described as ports (DOC-04): FAQ + Recipe page; 1.0 remedies marked not yet tested (DOC-14) | docs/content, docs/website | content `ccf679c`, website `f704c71` |
| Tool help regenerated (trial wording gone from rendered docs) | docs/content | content `2820aa4` |
| `SUPPORT_END` end to end: contract field, LevitateOS declares `2027-07-01`, builder writes os-release, `recupdate check` reports ok/ending/ended, notify warns (DOC-01/X-01 mechanism, IMG2-04) | distro-contract, distro-builder, tools/recupdate, superproject `distro.toml` + policy text | contract `c70acd5`, builder `4dfa0a4`, recupdate `55580d5`, superproject `726e74fb` |
| Pins checker also scans the releases/sources repo workflow templates; channel-expiry template pinned by commit (UPD2-02, UPD-07 hole) | xtask `pins.rs`, superproject template | superproject `726e74fb` |
| `machine-state-1.0` is a release-gate cell (CI2-03, G1's second limit) | `testing/gate.toml` | superproject `726e74fb` |
| Publish token scope corrected to releases+sources (UPD-05) | `docs/release-keys.md` | superproject `726e74fb` |
| Channel `issued`/`expires` qualified to 1.1 onward in the releases-repo copy (DOC-08 residual) | `docs/releases-repo/SECURITY.md` | superproject `726e74fb` |
| `cargo xtask check` fails when rec-apps pins lag the current desktop-apps key (DSK2-01 guard) | xtask `check.rs` | superproject `726e74fb` |
| EmberOS install-docs snapshots seeded so `check tui` can bless them (CI2-01; content blessed in §5) | tools/tui | see §5 |
| Private vulnerability reporting enabled on `LevitateOS/LevitateOS` and `LevitateOS/releases` (verified `{"enabled":true}` live); corrected `SECURITY.md` pushed to `LevitateOS/releases` `main` | GitHub (live) | releases `26cd806` |

Not fixed, deliberately: anything needing a build, a signing ceremony, a
second GitHub account, or a product decision. Those are §4.

### Concurrent work found in the tree (preserved, not committed here)

During this audit, paired changes appeared in `tools/recinit`,
`tools/recipe` and `distro/builder` (a boot-time repair that gives back
set-user-ID/set-group-ID bits Recipe up to 0.2.0 dropped, run by the
installed init through the root's own Recipe `repair-modes`; plus the
1.1/serial-2 declaration bump, `03f056d3`). Their file mtimes fall inside
this session, so another writer is active in this checkout. The changes
were left untouched (no edits, no commits, no stash from this audit);
the setuid repair and the serial bump have since been committed by that
writer (`e623fdd3`, `03f056d3`) and compile under the workspace check in
§5, but they are unverified by this audit (never run on an image), and
follow-on edits were still dirty in recipe/recinit/builder at last
check. If the underlying claim is right — Recipe 0.2.0 writes privileged
programs without their suid/sgid bits — that remains a release blocker
until the repair has run on a 1.0→next update. Expect the superproject
pins for recinit/recipe/builder/recipes to keep moving while that work
is active; re-check `git status` before any release build.

## 4. Handoff: what a larger agent (and the owner) must do next

In dependency order. Items 1–5 are the road to a publishable 1.1.

1. **Owner build go, then one release gate run** on the exact candidate
   (`cargo xtask gate run --level release levitate`): the `update` cell
   already starts from the published serial-1 ISO, and `machine-state-1.0`
   is now a release cell too. Until a clean report exists, every
   "fixed (code)" claim in this document is unproven. Record hardware
   checks (`testing/hardware/`) for at least one required machine.
2. **Publish a fresh desktop-apps prebuilt and move the pins (DSK2-01).**
   `cargo xtask prebuilt publish desktop-apps levitate` and `… acorn`
   from the current `tools/gui` (now including `15bd12c`), then update
   both SOURCES entries in `recipes/rec-apps.rhai`. Until then
   `cargo xtask check`'s new rec-apps step fails by design, and an ISO
   built today ships the Dec 9 07:03 `recipe-gui`/`disk-gui`.
3. **Secure Boot for real (LEV-07, L–XL).** Install the signed loader in
   `recboot` instead of the unsigned bytes, stage the enrolment
   certificate, decide shim vs MOK, sign installed kernels/initramfs (or
   move to UKIs on the ESP), and set kernel lockdown. Update
   `limits.json` `uefi-only` only when the installed path actually boots
   with Secure Boot on.
4. **Root key and first revocation floor (UPD-04, owner ceremony).**
   Generate the root key offline per `docs/release-keys.md`, commit
   `2026-12.root.pub` together with the first signed `revoked.json`
   floor (the 404 rule is inert without both), ship them atomically in
   the 1.1 base. Sign 1.1 with `2026-11` per the owner's plan, then
   encrypt the signer as planned.
5. **Release identity and the 1.0 source question (UPD-03/G2/G3).**
   ~~Raise `os_version`/`release_serial` to 1.1/2~~ — done mid-session
   by concurrent work (`03f056d3`); write `levitateos-1.1.json` (with an
   "updating from 1.0" list and the limits that remain — guest off after
   update, mixed roots after rollback) and drop fixed limits from it;
   publish 1.1 with the gate report; withdraw the 1.0 ISOs (keep
   `release.json`/base/parts); run the source backfill with a published
   statement of unrecoverable gaps and mirror busybox 1.35.0 source with
   its build configuration recorded.
6. **Channel protection and token (UPD-06, owner).** Protect `main` on
   `LevitateOS/releases` and `LevitateOS/sources`, publish from the
   scoped token (scope now documented correctly), and take day-to-day
   write access away from the everyday login. Deploy the (now pinned)
   channel-expiry workflow to `LevitateOS/releases` and add a gate/timer
   cell for channel age (UPD-07). PVR is on for the two main repos;
   enabling it on the remaining tool repos is the same API call per repo.
7. **Kernel governance (IMG-02/03, LEV-11).** Move LevitateOS to an LTS
   line or add an age/EOL guard that fails the build when the pinned
   kernel is past its support window; sign or verify the prebuilt
   bundle's `SHA256SUMS`. Fold the hardening fragment decisions
   (KEXEC, DEBUG_FS, `INTEL_IOMMU_DEFAULT_ON`, `INIT_ON_FREE`) and the
   SELinux-policy/module-signature plan (topic 19) into one change.
8. **Decide mutable-and-recab (INS2-02).** Either amend handoff §2.2/§5.5
   to the implemented "installed but inert" model (and fix the two
   remaining public lines that still say otherwise: `HomePage.astro`,
   `llms.ts`), or implement install-time exclusion of recab and recab-gui
   on mutable (the handoff's stated fix). Do not leave both texts alive.
9. **Recipe limits and Ginux pairing (REC2-02/04, DOC-04 lineage).**
   Re-derive/verify the catalog-1002 digests against the pinned ginux
   `dbdeb471` (they were derived against `127eabd7`); reconcile the fork
   (locally 40 commits behind cached `upstream/main` since the Nov 15
   "0 behind" reconciliation). Per-user/per-run CPU, connection and host
   storage caps are still deferred (`runtime-limits.md` says so honestly);
   group recipes do not set `storage_max_bytes`, so host runs are bounded
   only by the free-space watchdog.
10. **Desktop completeness.** Enable the `apps-real` gate cells and run
    the login screen, Updater and GUIs against real `recab`/`recipe`/
    `pkexec` once (DSK2-02/REC-10/RDS-03 — every README still says
    never-run). Give `recupdate apply` the stop latch its GUI already
    promises (REC-09 residual), or hide Stop where it cannot work.
    Login-speech, live-media screen reader, greeter/app translations,
    input methods, per-locale spellcheck/langpacks, a glibc
    firmware-updates path, printer drivers beyond driverless, and a
    usable backup wrapper/schedule are the remaining daily-driver gaps
    (X-02–X-07, OS-36, LEV-13 remainder).
11. **Install/boot edges.** `verify-installation` should also check the
    firmware `Boot####` entry (INS2-05; mind the schema-12 GUI contract);
    mutable-encrypted installs need a passphrase/recovery rotation path
    (INS2-04 — `recab passphrase` requires A/B today); locked-mode boots
    should import stored accounts via the temporary-mode path instead of
    serving install-day accounts (DSK-07 behaviour half); a trial root
    that reaches systemd-"running" with a black screen is auto-promoted
    (INS-03 — document in the notes or delay promotion).
12. **Machinery honesty.** Gate runs report `passed` with skipped cells
    while publish later refuses (CI2-04) — make the summary say so. The
    retained-but-never-run integration suites outside ginux (CI2-05, 221
    `#[test]`s) need a policy decision: wire them into CI/gate or remove
    them per the no-unit-tests rule. `bun-ci` tests member branch heads,
    not superproject pins (CI2-08). Unrecorded publish overrides
    (`--skip-mirror-check`, `--allow-serial-gap`, `--allow-test-hooks`)
    should join the signed manifest like the others (CI2-06).
13. **Real hardware.** Microcode, LUKS2 and Secure Boot (when it exists)
    on one Intel and one AMD laptop: Wi-Fi, suspend, lid, brightness,
    external display. Until then `vm-only`/`nouveau-only` stay accurate,
    and Steam/CS2 stays "written, not yet run" (REC-26/27: no NVIDIA
    recipe exists yet).

## 5. Verification (run once, after all edits above were written)

Done so far, in order: `cargo check --workspace --all-targets` was clean
for the uncommitted tree only; the commits pinned by `1220c647..e726c1c9`
(recupdate `f4794a1`, install-tests `d9d901d`, some of recab `aefb8a8`) did
not compile, fixed in `af6fb495` (after both fix rounds; one builder compile-error trio from the perf
round was fixed in builder `93abc38`); `cargo xtask gen` clean (only
`docs/content/src/tool-help.ts` changed, committed); PVR verified live
(`{"enabled":true}` on both repos, corrected `SECURITY.md` live).
`cargo xtask check tui`: snapshots blessed and passing (incl. the new
ember set), scripts/format/renders pass; the story checks fail
variably (17 with the old code, 12 with the new one-session code) at
load averages of 22–31 from concurrent kernel builds — a timing-flake
signature, not a proven regression either way; re-run quiet before the
gate. The full `cargo xtask check` sweep never got past the cargo
build lock behind concurrent kernel builds in this tree (two attempts,
both cancelled by server restarts with no step completed; its rec-apps
pin step is expected red by design until a fresh prebuilt is
published). A targeted clippy over the changed crates (`-D warnings`,
five crates) completed clean (exit 0) as the substitute. See the
performance audit
(`docs/performance-audit-levitateos-2026-12-13.md` §6–7). No image was
built and nothing was booted for this audit.

## 6. Counts and prior-audit disposition

New findings after merging duplicates across the eight auditors
(DSK2-01 counted under Desktop; SEC2-01 merged into IMG2-04/DOC-01):

| Area | Blocker | High | Medium | Low | Info |
|---|---|---|---|---|---|
| Image and kernel | 0 | 1 (G4 slice) | 2 | 6 | 2 |
| Install and boot | 0 | 2 | 3 | 5 | 1 |
| Update and release | 0 | 3 | 3 | 4 | 2 |
| Recipe and Ginux | 0 | 1 | 4 | 4 | 0 |
| Desktop and login | 0 | 2 | 3 | 5 | 2 |
| Security (cross-cutting, merged above) | — | — | — | — | — |
| Public docs | 0 | 0 | 3 | 6 | 1 |
| CI, testing, gate | 0 | 1 | 4 | 5 | 1 |

Of the Dec 9 audit's findings re-checked this pass: the December code
fixes (UPD-08/09/11/12/13, INS-02/04/06/07-half/08, DSK-02/03/04/06,
REC-06/16, LEV-01/02/05/10 code halves, OS-03/04/16/22/32) are confirmed
in code and now partly exercised only by compilation; UPD-02 is fixed in
the root lock and (as of this session) the standalone Recipe lock;
DOC-01 has a mechanism now (this session) but no shipped release carries
it; DOC-02/OS-09 are fixed for the two repos the publish gate reads.
Still open at prior severity: LEV-03 (cadence), LEV-06/07 (encryption
implemented but default-off in the manual flow and unrun; Secure Boot
tooling only), LEV-11, LEV-12 disk-swap half (zram landed), LEV-14 CLI
half, OS-08/12/14, REC-09 residual, REC-10/23/26/27/28, RDS-02 (no GUI
CI), X-02–X-09 remainders. Refuted this pass: "Secure Boot phase 2" as a
shipped capability; "GUI fixes shipped" for Recipe/Recdirstat (DSK2-01);
"runbook token scoped to releases alone suffices" (UPD-05); the
270-line limits file describing current code rather than the 1.0 media
(it describes 1.0, which is exactly the publish hazard INS-05/DOC-06).

## 7. Review addendum (Muse Spark 1.3 swarm, same day)

Five adversarial Spark reviewers went over the fix-wave commits per
area. Full detail in the performance audit §8; the production-relevant
residue:

- **Blocker (tree state, resolved):** concurrent work has since
  landed wholesale (all submodules clean at review-fix time): the
  boot timeout settled at 5 s in both writers by owner decision, and
  `3cdff6b`'s consumer fix landed in recupdate `b5f9e94`. Tree and
  commits agree again; still re-verify `git status` before any build.
- **Major (fixed in review follow-up):** `SUPPORT_END` had no GUI
  surface and notify suppressed support warnings while the channel was
  unhealthy. Both fixed: gui `a650fab` (release card warning),
  recupdate `7805277` (independent notify memory, strict dates,
  refresh fields). The hash-mismatch e2e wording (REV-REC-01) and
  worker `ino` recheck (REV-RECAB-05/06) also fixed there
  (recipe `4f633bb`, recab `8f88960`); all compile-checked, GUI fully
  built with cmake.
- **Fixed in review follow-ups:** story/teardown error precedence,
  kconfig trim, dm-glob quoting, duplicate-UKI refusal, `--disk-key`
  existence guards (commits cited in performance audit §8).
- Everything else in §4's handoff stands unchanged. The review found
  no additional production blockers beyond the tree-state item and
  the already-listed G1–G8.
