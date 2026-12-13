# Release readiness: when can LevitateOS and AcornOS be published and marketed?

## What stands between 2026-11-18 and a public release of both ISOs

State: superproject `6df2b7fb` passed every scenario on both distros (build, desktop boot, A/B and mutable installs; the 1.0 to 1.1 update through a local signed channel was run by hand on LevitateOS only, no scenario repeats it yet). The public key is committed (`distro/keys/release/2026-11.pub`), `LevitateOS/releases` exists (public, holding both 1.0 releases and their channel files; its `SECURITY.md` is still the old text), and `release publish` exists (with refresh, resign, revoke, site, sources, sources-check and withdraw). Kinds: **W** = work Claude does, **D** = decision only the owner can make, **O** = owner action (signing, uploads, publishing).

1. **D** One batch of decisions (asked and answered 2026-11-18: 1.0 labelled preview, VM-tested; category parts; written offer plus source manifest; all defaults below accepted): the first release's label and what it may lack (real laptops, disk encryption, Secure Boot, codecs); where an ISO over 2 GiB is hosted (answered: category parts, section 11 of release-engineering.md); how GPL source is provided; and the small defaults below.
2. **W** ISO over 2 GiB: owner decision 2026-11-18, `release-engineering.md` section 11. The package cache leaves the ISO and is cut by category into parts of under 1.5 GiB; `release publish` uploads them as assets of the same GitHub release, listed in the signed manifest; the installer downloads and verifies the parts it needs (`recupdate fetch-parts`). Both ISOs end up around 1.1 GiB.
3. **W** LevitateOS Fedora branding out of the lock: `fedora-logos`, `f45-backgrounds-*`, `desktop-backgrounds-kde`, `kde-settings*`, `plasma-lookandfeel-fedora` (dnf `--exclude` in lock generation, `desktop-todo.md` sections 1 and 2). Needs a re-lock, no build. Check Acorn's `alpine-release` and os-release text the same way.
4. **W** Source for the GPL and LGPL packages: a source manifest from the locks (every SRPM and APK source with URL and hash) and the offer text, written by `build release`. Alpine pins can disappear, so the same step keeps what the offer points at.
5. **W** Licence notices: the overview inside the image and on the website, and `SECURITY.md` for the superproject, the website and the releases repository.
6. **W** Website: download page filled from the release manifest (version, ISO URL, SHA-512, size), the `/releases/<os>/<version>` notes route that `release_notes` points at, "planned for 2027" removed from the download and home pages and `variants.ts`, footer links for security and licences. Built locally, not deployed.
7. **W** Release notes for each distro with the known limits (UEFI only, Secure Boot off, no encryption, x86_64 only, tested in VMs only if laptops stay untested), and the stale statements in this document and in `daily-driver-audit.md` corrected.
8. **W** One verification: `cargo xtask build release levitate` and `acorn`, then every install scenario and `desktop-boot` on both. Starts only when items 2 to 7 are written.
9. **W** Release set per distro prepared: `release.json` written, ISO, `.sha512`, notes. Unsigned and unuploaded.
10. **O** Back up `~/.config/levitate/release.key` offline. Done: the owner backed it up offline before 2026-12-07.
11. **O** (optional, may follow the release) Two real laptops, one Intel and one AMD, per `daily-driver-audit.md` stage 2. The owner has named the two test laptops (before 2026-12-07). Decision 1 says whether testing on them gates the release.
12. **O** The publish step, only after an explicit yes: `cargo xtask release publish levitate` and `acorn` (signs, uploads, writes `channels/<os>/stable.json`), the website deploy, and retiring the old "Boot to shell" `v.0.1.0-alpha` release (done: the owner handled the old alpha release before 2026-12-07).

Status 2026-11-18 evening: items 2 to 7 are written and committed, unbuilt and unrun: category parts (builder, `recupdate fetch-parts`, recsetup, `release publish` and `release site`, install scenarios serving the parts from the host), Fedora branding out of the LevitateOS lock (`desktop.exclude`, Breeze instead of Fedora's theme), `SOURCES.txt` and `LICENSES.txt`, the website (reads `docs/website/src/data/releases.json`, notes at `/releases/<os>/1.0`, `/licenses`), `SECURITY.md` (the releases repository's copy waits in `docs/releases-repo/`; private vulnerability reporting is not enabled: it is off as of 2026-12-07, see runbook step 1). Known gaps carried into the notes: `SOURCES.txt` lists SRPM and APK source hashes as `unknown` (mirroring the sources comes before any stable promotion), and AcornOS has 35 licence identifiers with no text in `MISSING.txt`. Item 8, the one verification, is next.

Verification 2026-11-18 (pushed `05e8e754`): `build release` of both distros, `desktop-boot`, and on both `install`, `test-installed-boot`, `automated-login`, `runtime`, `login` in A/B and mutable, `other-root` in A/B all passed; the LevitateOS 1.0 to 1.1 update passed through a local signed channel, run by hand (`recupdate apply` on mutable, `recab update` on A/B), not by a scenario; AcornOS was not updated. The `update` scenario (topic 03) now repeats it on both OSes from published releases and has not run yet. The install scenario fetched the category parts from a local signed channel; its negative check (a folder without parts must fail with "Parts still to fetch") passed. Sizes: LevitateOS ISO 1.63 GiB, parts 0.48/0.09/0.05/0.11/0.00 GiB; AcornOS ISO 1.3 GiB, parts 0.33/0.10/0.07/0.11/0.00 GiB. Only lint-level edits (clippy casts and type aliases in `tools/recipe`, `distro/builder`, `testing/install-tests`) were made after the build. The ISOs were not re-verified for them.

Release folders ready (unsigned, nothing uploaded): `.artifacts/out/levitate/releases/release/A1dxUUdTNMkuVDDA/` and `.artifacts/out/acorn/releases/release/A1e8E8G9C6alXhDL/`, each with the ISO, its `.sha512`, `base`/`boot`/`recipes` archives, five `parts-*.tar.zst`, `SOURCES.txt` and `release.json` (version 1.0, serial 1). The website's release notes are in `docs/website/src/releases/`.

Published 2026-11-18 (owner's yes): LevitateOS 1.0 and AcornOS 1.0 (serial 1) are releases `levitateos-1` and `acornos-1` in LevitateOS/releases, with the signed channel files `channels/<os>/stable.json` (+ `.sig`); both signatures verify against `distro/keys/release/2026-11.pub`. Runbook steps 2 and 5 are done (the owner did 5 before 2026-12-07; step 1's key backup is done, but its private vulnerability reporting half is still off as of 2026-12-07). Step 3 is open: the releases repository's `SECURITY.md` is the old text, with no e-mail address and no channel or bridge section; the new copy waits in `docs/releases-repo/`. Step 4's releases data is committed; the website deploy is not confirmed.

Publish runbook (owner, in this order; each step needs the owner's yes):
1. Back up `~/.config/levitate/release.key` offline (done by the owner before 2026-12-07); enable private vulnerability reporting on LevitateOS/LevitateOS (still open: `gh api repos/LevitateOS/LevitateOS/private-vulnerability-reporting` reports `{"enabled":false}` as of 2026-12-07; enable it with `gh api -X PUT repos/LevitateOS/LevitateOS/private-vulnerability-reporting -F enabled=true` before publish).
2. `cargo xtask release publish levitate --dir .artifacts/out/levitate/releases/release/A1dxUUdTNMkuVDDA` and the same for `acorn --dir .artifacts/out/acorn/releases/release/A1e8E8G9C6alXhDL` (fills and signs `release.json`, uploads every asset to GitHub release `<os>-1` in LevitateOS/releases, writes `channels/<os>/stable.json`).
3. Copy `docs/releases-repo/SECURITY.md` over the old one at the root of LevitateOS/releases.
4. `cargo xtask release site levitate --dir ...` and `acorn`, commit `docs/website/src/data/releases.json`, then deploy the website. The releases data is committed; the deploy needs its own yes and is not confirmed yet.
5. Retire the old "Boot to shell" `v.0.1.0-alpha` release of LevitateOS/LevitateOS. Done: the owner handled it before 2026-12-07.

From the release after 1.0 on, `release publish` publishes only what the local gate passed (`docs/production-readiness-designs/21-testing-and-ci.md`, parts 2 and 4). The procedure:
1. `cargo xtask gate run --level release <distro>` on a clean tree (or the Saturday timer, `cargo xtask gate timer install`). It builds the products, runs the cells of `testing/gate.toml` and writes a report under `~/.local/state/levitate-gate/reports/`; `cargo xtask gate status` shows what did not pass and how to rerun it. `--kind relock` is taken only when nothing changed in the kernel, the installer apps or the desktop inputs since the published release's `verification.commit`; otherwise the run is `full`.
2. The hardware checks of `testing/hardware/checklist.md` on the machines of `testing/hardware/machines.toml` (all required machines for `full`, one with the "Boot and login" lines for `relock`), each recorded with `cargo xtask gate record-hardware`, and `cargo xtask gate record --report <id>`; commit `testing/verification/` with the release.
3. `cargo xtask gate check <distro>` says whether publish will take it; then `cargo xtask release publish <distro>` without `--dir` publishes the release folder of that report (its ISO sha256 checked again) and writes `verification` {gate, kind, report, commit} into the signed `release.json`. `--allow-unverified "<reason>"` publishes without the gate and records `{gate: overridden, reason}` instead.

No signed release after 1.0 may be published without the set-user-ID repair in its initramfs (`docs/v1.0.0-issues.md`, issue 2): without it every system updated from 1.0 is left without a working `sudo`, `su` and `pkexec`. Before publishing, for each distro:
- `cargo xtask test update <distro> --mode ab --from-release <os>-1` and the same with `--mode mutable` pass; the scenario compares the mode of every set-user-ID and set-group-ID file with Recipe's receipt after the restart. Neither has been run with this check.
- Issue 2's open part has an answer: 1.0's Recipe refuses to update a group that holds a set-user-ID file once the group's recipe changes (`desktop-libs` with `pkexec` on LevitateOS, `xlibre` with `Xorg.wrap` on AcornOS; both recipes have changed since 1.0), and the update stops there.

Defaults taken unless the owner says otherwise: Recipe's version is 0.2.0 (published 2026-11-17, decision 3 closed); ISO byte-determinism is not a release requirement; the release is built from `LevitateOS/ginux:main` (decision 5 closed, it already carries every merged upstream PR); no analytics; support through GitHub issues only; "daily driver" wording stays out of the first release.

Not blockers for a first release, listed as known limits in the notes: stage 4 (codecs install and remove, `ld.so.cache`), disk encryption, Secure Boot signing, NVIDIA proprietary driver, hardware checklist. Systems built before 2026-11-18 cannot `recab update`, and schema-1 systems need a reinstall; nobody outside the owner runs them.

The sections below are the research of 2026-11-11 and are kept as background; where they disagree with this list, this list wins.

> 2026-11-15 (corrected 2026-12-09): section A3 (the P14 "public update channel" with Pages, per-distro keys, trial and fallback) and "base and desktop systems" as image contents are superseded by docs/release-engineering.md: signed releases named 1.0, 1.1, ... published at github.com/LevitateOS/releases, `recupdate`, `recab update`, `recupdate apply` and the Updater app, one Ed25519 key on the owner's machine, and the desktop as Recipe group recipes (docs/product-handoff.md §2.4). LevitateOS 1.0 and AcornOS 1.0 were published there on 2026-11-18; 1.1 is not published. The 1.0-to-1.1 update path ran once by hand and no committed scenario runs it yet.

Research of 2026-11-11. The question: what has to be true before the two
systems can be offered for download, and before they can be marketed.

How it was made: the repository's own release definitions were collected and
compared: the agreed release scope in
[ginux-contribution-task-list.md](ginux-contribution-task-list.md) (PRD01–PRD19),
recab's [P14 release engineering](../tools/recab/RELEASE-ENGINEERING.md),
[release/updates/README.md](../release/updates/README.md), the
[daily-driver audit](daily-driver-audit.md) of the same day,
[desktop-todo.md](desktop-todo.md), the website's
[PUBLISHING_CHECKLIST.md](website/PUBLISHING_CHECKLIST.md) and pages, both
`distro.toml` files, and the open GitHub issues. Nothing was built or booted.

## The answer in short

**Nobody has written down what "ready to publish" means for the distros as
products.** Three partial definitions exist, written for different purposes,
and they do not agree on what the first release contains:

| Source | What it calls done | Desktop included? |
|---|---|---|
| Agreed release scope, PRD17–PRD19 (user, 2026-11-08) | Recipe/Ginux production acceptance, plus both distros' base and test-install-base products through build, boot, installer PTY, install and A/B update under libvirt | **No.** "Desktop products … are outside that agreed verification scope" (README) |
| P14 release engineering (approved 2026-11-11) | A signed public update channel that installed systems of both distros check, download and apply from, with trial and fallback | Yes: "base and desktop systems" |
| Positioning (README, website) | LevitateOS is "the daily-driver workstation"; each ships "a live ISO with and without a desktop"; website: "Planned for 2027" | Yes, by implication |

The GitHub epic for this exact question,
[LevitateOS/LevitateOS#28](https://github.com/LevitateOS/LevitateOS/issues/28)
with [#29](https://github.com/LevitateOS/LevitateOS/issues/29) "define
production-readiness gates", was opened in April 2026 and never filled in. It
points at paths that no longer exist (`distro-variants/`, `BACKLOG.md`,
`docs/manual-install-plan.md`).

So the first thing needed was a decision, not work: is the first public
release the text-mode system, or the desktop?

**Decided (the user, 2026-11-11): desktop first.** The first public release of
each distro includes its desktop ISO, so it needs Gates A, B and C. The agreed
PRD19 text-mode scope stays as a prerequisite inside Gate A; it is no longer the
whole of the first release. The gates:

- **Gate A — publishable.** A download can sit on the website without lying.
  This is roughly the agreed release scope plus the update channel, legal and
  release mechanics.
- **Gate B — marketable as what the README promises.** LevitateOS a daily
  driver, AcornOS its small and strict sibling, both with a desktop.
- **Gate C — the launch itself.** The website and the launch material.

None of the three gates is met today. Gate A is the nearest: most of its
code exists and mostly needs running, fixing what the run finds, and
outside merges. Gate B is months of work (the audit's five stages).

## Gate A — publishable

### A1. Recipe and Ginux production acceptance

The task list's own completion rule: PRD17 is done "when the complete declared
release scope passes and the user accepts the supported production outcome".

| Item | State |
|---|---|
| PRD02, 03, 04, 06, 08 | done |
| PRD18 declared `NEEDS` (a required deliverable, not a follow-up) | implemented and verified locally; maintained-source delivery open |
| PRD10 catalog (155 cases), PRD11 consumers, PRD12 lifecycle | pass locally on a candidate tuple; final-source acceptance open |
| PRD14 bootstrap/packaging from durable inputs | done on an earlier pair; reopened for the final source and the new version |
| PRD01 distributable runtime source | open |
| PRD05 integrate the merged storage source | **blocked on upstream merges** |
| PRD07 contribution waves | open; 14 PRs (#207, #232–#248) wait on the upstream maintainer |
| PRD09 security acceptance on the final source | partial receipts |
| PRD13 hosted CI | local pass; hosted Linux acceptance pending |
| PRD15 callers and docs agree with the code | in progress |
| PRD16 record and wire the final delivery | open |
| PRD17 present acceptance, get publication approval | open |

Two questions in it wait on the user: the **new Recipe version number**
(0.1.4 is already published) and the **scope of ISO byte-determinism**. Final
packaging is stopped until the version is chosen.

Outside dependency: PRD05 and PRD07 depend on Greg Kurtzer merging upstream.
Nothing here controls when that happens. If the release must not wait, the
fallback the AGENTS.md delivery decision already allows is shipping from
`LevitateOS/ginux:main`, which still needs PRD05's merged storage source or
an explicit decision to ship without it.

### A2. Both distros pass the product acceptance (PRD19)

For **both** LevitateOS and AcornOS, on the final Recipe/Ginux/image
combination:

- real Fedora RPM and Alpine APK production with pinned assets, full rootfs;
- separate installed-system and live-overlay products, metadata kept through
  EROFS and recstrap;
- the pinned prebuilt kernels (7.3.3 for LevitateOS, 6.18.62 for AcornOS);
- the full test-install-base ISO and its test-live-ssh parent, with provenance and hashes;
- live boot, SSH readiness, and real interaction with the installer in a PTY;
- the public install path, installed boot, login and runtime scenarios;
- A/B update, activation and recovery.

Done when these pass on current code:

```
cargo xtask test all levitate
cargo xtask test all acorn
cargo xtask test ab-update levitate
cargo xtask test ab-update acorn
```

State: they passed on 2026-11-09, which is 165+ superproject commits ago and
before the kernel swap and the recab rewrite. CI's "Products and scenarios"
job has been red or cancelled for about 40 runs since 2026-11-08. A fresh
build of both, then fixing what it finds, is the work.

### A3. A working public update channel (P14)

P14's own completion rule: "complete only after the real public origin,
generated public trust and matching signed payloads exist, both distro
installations check/download/apply through Recipe against them, and applicable
trial/fallback evidence passes."

| Step | State |
|---|---|
| Contracts, signing roles, part transport, installed reader | implemented |
| Pages site, immutable releases, signing environment, per-distro keys | provisioned 2026-11-11 |
| Metadata-only deployment, verified through Recipe | passed 2026-11-11 |
| Release runner | not registered |
| Signed release payloads, a baseline and a newer release | none |
| Installed systems update from the public origin, trial and fallback | not run |
| Installed defaults switched from `channel = "development"` to the production policy | not done (both `distro.toml`) |
| Promotion to `stable` | not done |
| Offline backup of the release key | done: the owner backed up the release key offline before 2026-12-07 |

Without A3 a published release cannot receive a single security fix after the
person installs it. That makes A3 a publishing requirement, not polish.

### A4. Release artifacts and identity

- Each release: the live ISO, its `.sha512` beside it (promised by the
  getting-started page), provenance, and the signed `release.json` set.
- A version. Both `distro.toml` files already say `os_version = "1.0"` and
  release `sequence = 1`. Confirm that the first public release really is
  1.0, or lower it to a preview number, before anything is tagged.
- The download page lists version, architecture, format and checksum
  "once a published artifact exists" (`download.astro`); `variants.ts` still
  types the release by hand until the generator emits it.
- The only public GitHub release is "Boot to shell" `v.0.1.0-alpha` (January
  2026), an old pre-release from before the current design. The owner has
  handled it (before 2026-12-07), so it is not taken for the current system.

### A5. Legal (nothing exists yet)

Neither the repository nor its docs mention any of this:

- **Fedora's trademarks.** The LevitateOS lock carries `fedora-logos`,
  `plasma-lookandfeel-fedora`, `kde-settings*` and `f45-backgrounds-*`, and the
  look patches Fedora's files. The audit already says these must go "before
  anything is published under the LevitateOS name". It needs the dnf
  `--exclude` list (`desktop-todo.md` section 1) and replacement packages.
  Check the base image for Fedora branding too (`fedora-release*`, os-release
  text, boot menu strings), not only the desktop.
- **Alpine's name and logo** in AcornOS: same check, lower stakes.
- **Source for the GPL and LGPL packages.** An ISO that ships GPL binaries
  (the kernel, coreutils/BusyBox, glibc, much of Plasma and LXQt) has to come
  with their corresponding source or a valid offer for it. Pointing at
  Fedora's and Alpine's mirrors is common practice but may not be enough
  on its own. Decide how source is provided, for example by mirroring the
  locked SRPMs, APK sources and kernel source next to each release, and
  check it with someone who knows the licenses. The owner has arranged a
  licensing reviewer (before 2026-12-07); the design is in
  `production-readiness-designs/04-source-and-licence-compliance.md`.
- **License notices in the image**: each package's license files, and an
  overview reachable from the system.
- **The names "LevitateOS" and "AcornOS"**: the owner did the trademark
  search (before 2026-12-07).

### A6. Honest documentation and a clean project front

- Website P0.4: claims match the product, statuses are dated, no unshipped
  features implied. True today ("Not released yet"); has to be re-checked
  against whatever ships.
- The stale statements the daily-driver audit lists (`desktop-todo.md`,
  `install-tui-todo.md`, recab's REQUIREMENTS header, `docs/desktop.md`,
  `recipe-sources.md`).
- Reporting a vulnerability privately: `SECURITY.md` was written 2026-11-18;
  the owner backed up the release key and set up the security@ mailbox (before
  2026-12-07). Private vulnerability reporting is still off as of 2026-12-07
  (`gh api repos/LevitateOS/LevitateOS/private-vulnerability-reporting` reports
  `{"enabled":false}`); it has to be enabled with
  `gh api -X PUT repos/LevitateOS/LevitateOS/private-vulnerability-reporting -F enabled=true`
  before publish. GitHub Discussions is off; decide where users ask for help
  (issues alone is a valid answer).
- Release notes per release: what is in it, the known limits (UEFI only,
  Secure Boot off, no encryption, x86_64 only), how to report problems.
- Close or rewrite the stale issues #19–#31; #28/#29 should point at this
  document or its successor.

## Gate B — marketable as the README describes them

The README sells LevitateOS as "the daily-driver workstation" and promises
both systems "a live ISO with and without a desktop". The
[daily-driver audit](daily-driver-audit.md) found that no desktop image has
ever come out of the pipeline. Its five stages are the completion
requirements here, and each needs the one before:

1. **It boots.** Both desktop ISOs built from today's locks; `desktop-boot`
   passes; install from the desktop ISO in a VM and log in; both in the local
   release run (CI runs only the quick checks); CI green. (Also
   `desktop-todo.md` section 12.)
2. **It works on a real laptop.** CPU microcode loaded early. One Intel and
   one AMD laptop per system: Wi-Fi, sound, Bluetooth, suspend, lid,
   brightness, external screen. This also produces the hardware statement the
   download page's requirements table needs.
3. **It survives a week.** Decide where computer state lives on an A/B
   install so Wi-Fi, passwords, users, printers, time zone and hostname can
   change (today all fail, because `/etc` is read-only). The current recab
   through `ab-update` on both. AcornOS's session gaps (Bluetooth audio, screen
   lock, emoji, translations, `gdbus`).
4. **It has the software.** Recipe adds menu entries, icons and file types
   (`XDG_DATA_DIRS`, caches); the first desktop recipes from decision 13
   (OnlyOffice, mail, media and graphics, chat, developer tools); the H.264
   and AAC codec recipe (`codecs`) on LevitateOS (written 2026-11-16, not run); an installable agent. AcornOS: the
   step that lets it run a program it did not link. The three maintenance
   apps (Recipe, System, Disk) run in an image against the real tools
   (`gui-ux-gaps.md`: 61 of 231 gaps done).
5. **It stays safe for months.** Gate A3 running for real; a re-lock and
   rebuild cadence that keeps Firefox within about two weeks of upstream;
   update notices in the session; disk encryption; Secure Boot signing.

Plus the look the marketing will show: LevitateOS's own Global Theme and SDDM
theme, AcornOS's LXQt theme and login theme, the wallpapers (one decision still open),
Plymouth, first-login welcome (`desktop-todo.md` sections 2 and 10, decision 7).

Where the line could be drawn: stages 1–3 make a desktop that can honestly be
called a **preview**. "Daily driver" in marketing needs stage 5, and stage 4 at
least for LevitateOS.

## Gate C — the launch

The website's [PUBLISHING_CHECKLIST.md](website/PUBLISHING_CHECKLIST.md)
(2026-02-16) is the existing launch list. Its P0 items still open:

- **Domain:** remove the old apex `A`/`AAAA` records, point the apex at
  Pages, choose one canonical host and redirect the other.
- **Deploy:** latest Pages deployment matches the commit; a known rollback
  target.
- **Pages work:** header and mobile navigation checked.
- **SEO baseline:** titles, descriptions, canonical, OpenGraph and Twitter
  cards, sitemap, `robots.txt`, social image.
- **Accessibility:** contrast, keyboard, focus, reduced motion, alt text.
- **Performance:** no layout shift, sensible image sizes, no console errors.
- **Hygiene:** no secrets, legal links in the footer.
- **Analytics:** the checklist asks for one privacy-respecting tool and three
  events. Decide whether the project wants any analytics at all.
- **Go/no-go:** 24 hours of stable routing, no open P0.

And for the launch itself (checklist P1.6, and `desktop-todo.md` section 12):
screenshots of both desktops, light and dark, from pipeline-built images;
a short demo loop; launch posts for the places it will be announced; a
small press section (logos, one-liner, links); uptime monitoring.

The screenshots depend on Gate B stage 1: no real desktop screenshot can exist
before a desktop image does.

## Decisions

Made:

1. **What is the first public release:** the desktop (Gates A, B and C), not
   the text-mode system on its own. The user, 2026-11-11.

Waiting on the user:

2. **Its version and label:** keep `1.0`, or a preview number. With the
   desktop first, this also decides how far into Gate B the first release
   goes: stages 1–3 make an honest *preview*; calling it a *daily driver*
   needs stage 5.
3. **The new Recipe version number** (0.1.4 is taken). Final packaging waits on it.
4. **ISO byte-determinism scope** (asked earlier, unanswered).
5. **Ship without upstream Ginux merges?** If upstream does not merge PRD05/07,
   whether to release from `LevitateOS/ginux:main` and when.
6. **How GPL source is provided**, and whether to have the licensing checked.
   The owner has arranged a licensing reviewer (before 2026-12-07).
7. **Analytics on the website:** yes (which) or none.
8. **Support channel:** issues only, or Discussions or a forum.
9. **Key backup** before the first public install. Done: the owner backed up
   the release key offline (before 2026-12-07).
10. **Which of stage 5 the first release needs:** disk encryption and
    Secure Boot signing are each weeks of work. Required for the first
    desktop release, or listed as known limits in its release notes?
11. **Real hardware for stage 2:** which Intel and AMD laptops are
    available to test on, and whether AcornOS is tested on both or one.
    The owner has named the two test laptops (before 2026-12-07).

## The path, desktop first

Steps on the same line can run side by side; each line needs the ones before
it only where it says so.

1. **Decisions 2–4 and 10.** They set the target; nothing tagged before them.
2. **Declaration work that needs no build**, in parallel with step 3:
   - strip Fedora branding: the dnf `--exclude` list, replacement packages,
     own theme pieces (A5, `desktop-todo.md` sections 1–2);
   - decide where computer state lives on an A/B install, then write it into
     recab and the image (B stage 3). This is the largest design gap and
     blocks every everyday setting, so it should start first;
   - microcode in recinit/recuki (B stage 2);
   - Recipe menu, icon and file-type integration, the codec recipe (written 2026-11-16, not run), the
     first desktop recipes (B stage 4);
   - decide GPL source provision; write `SECURITY.md` (A5, A6).
3. **First build of everything from current code:** both distros' base,
   test-live-ssh, test-install-base and release. Fix until `test all`,
   `ab-update` and `desktop-boot` pass on both, plus an install from the
   desktop ISO that logs in. Products and scenarios run locally, never in CI;
   get CI's quick checks green (A2, B stage 1). Builds only when the user
   asks.
4. **Real laptops** with the built desktop images (B stage 2), once step 3
   passes. It also produces the download page's hardware statement.
5. **A week on it:** the step 2 state design built and run; AcornOS's session
   gaps closed; the three maintenance apps run against the real `recipe` and
   `recab` (B stage 3).
6. **The update channel live:** keys backed up, runner registered, a signed
   baseline and newer *desktop* release, an installed desktop updated from the
   public origin with trial and fallback, promoted to stable (A3). Then the
   re-lock and rebuild cadence that keeps Firefox current (B stage 5).
7. **Recipe/Ginux acceptance on the final source:** PRD09, 13, 15, 16 and
   PRD17 presented (A1). PRD05/07 wait on upstream; decision 5 covers the case
   where they do not arrive.
8. **Launch:** website P0, screenshots of both desktops light and dark from
   the step 3 images, release notes with the known limits, legal pages, tag,
   publish, announce (A4, A6, Gate C).

## Known issue on 1.0 systems: group files upstream dropped

LevitateOS 1.0 and AcornOS 1.0 install a group (`printing`, `audio`, ...) from its pinned URLs. Alpine deletes superseded builds from a branch, so on AcornOS 1.0 some of those URLs already answer 404 (23 on 2026-12-07); Fedora's release tree moves to the archive host at Fedora 45's end of life. The 1.0 Recipe has no mirror fallback (`release-engineering.md` section 13), and 1.0's release recipes carry the old URLs. Two routes reach these systems. Both are checked in VMs first (scenarios `release-1.0-cache-workaround` and `late-update-from-1.0`); publish them on both 1.0 release pages as a known issue once they pass (D9, D13 of the design).

**Now, without an update.** Every system group's pins are in the signed parts of the release the machine runs. As root, with the category that holds the group (`recupdate fetch-parts --list` shows them; `printing` is in `system`):

```sh
recupdate fetch-parts --list            # shows each category part and its size
RECUPDATE_RECIPE_CACHE_DIR=/var/cache/recipe-parts recupdate fetch-parts --categories system
RECIPE_CACHE_DIR=/var/cache/recipe-parts recipe --system install printing
rm -rf /var/cache/recipe-parts           # the cache is not needed afterwards
```

`fetch-parts` checks the release signature and each part's hash; Recipe checks each file by its pin. `/var` is used because `/usr` is read-only on A/B installs. This is command-line only: the GUI's pkexec path does not pass the variable. On AcornOS it covers every system group; on LevitateOS, the default set. After the `rm`, recupdate's record `/var/cache/recupdate/parts/1/parts-<category>.done` stays, so running the workaround again for another group of the same category unpacks nothing; remove that record first (`rm /var/cache/recupdate/parts/1/parts-system.done`).

**A late update from 1.0.** The update runs the booted 1.0 Recipe, which has no mirror. If upstream dropped a file the new release pins before a 1.0 system updates, `recab update` (or `recupdate apply`) stops at step 3 and leaves the booted root unchanged. The remedy, as root (`<serial>` is the folder `recupdate fetch` printed, `<os>` is `levitateos` or `acornos`). `RECUPDATE_RELEASE_FILE` is needed because the 1.0 `fetch-parts` otherwise accepts only the serial the system was built from:

```sh
cd /var/cache/recupdate/<serial>
for part in $(grep -o '"parts-[^"/.]*"' release.json | tr -d '"' | sort -u); do
  curl -fL -o "$part.tar.zst" "https://github.com/LevitateOS/releases/releases/download/<os>-<serial>/$part.tar.zst"
done
RECUPDATE_RELEASE_FILE=/var/cache/recupdate/<serial>/release.json \
  RECUPDATE_RECIPE_CACHE_DIR=/var/cache/recipe-parts \
  recupdate fetch-parts --from /var/cache/recupdate/<serial>
RECIPE_CACHE_DIR=/var/cache/recipe-parts recab update      # or recupdate apply on a mutable install
rm -rf /var/cache/recipe-parts
```

A 1.0 base has no `gh`; the loop downloads each part `release.json` lists (`parts-<category>.tar.zst`) with curl. Without curl, the same loop with `wget -O "$part.tar.zst" "<the same URL>"` in place of the curl line does it.

Once a system runs a release with the mirror Recipe, later updates and group installs fall back to the mirror by themselves.

**Rebuilding 1.0 from the repository.** Check out the commit a 1.0 release was built from (the tags `levitateos-1.0` and `acornos-1.0`, D12) in a worktree, run `cargo xtask mirror fetch --repo <worktree>` from the current checkout, then build in the worktree: the 1.0-era builder reads its store first and never needs the dead URLs.
