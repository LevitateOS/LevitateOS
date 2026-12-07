# Docs, release notes, website and security reporting telling the truth

Findings covered: OS-09 (high), LEV-16 (medium), X-08 (medium), LEV-20 (low), ACO-17 (low), ACO-18 (low), ACO-19 (low), ACO-20 (low), OS-43 (low), REC-33 (low), REC-41 (low), REC-42 (low)

Design only. Nothing here was built, deployed or run. Read-only checks made on 2026-12-07: the code and docs cited below, `gh api .../private-vulnerability-reporting` on six repositories, `gh release view levitateos-1`, and the built trees under `.artifacts/store/configured/*/tree`.

## Problem

There are two kinds of problem. Some public statements are false or leave things out: the release notes, privacy page, home page and docs. The security contact does not work. And internal docs and comments contradict the code. The root cause is the same for all of them. Every claim is hand-written in a separate place, and nothing ties it to the evidence or to the code it describes.

### OS-09: the security contact does not work

- `SECURITY.md:9` sends reporters to GitHub private vulnerability reporting (PVR) on LevitateOS/LevitateOS. `gh api repos/LevitateOS/LevitateOS/private-vulnerability-reporting` returns `{"enabled":false}`.
- **Wider than the audit says:** PVR is also off on `releases`, `recipe`, `website`, `desktop-apps`, `recipes` and `recab`. `docs/releases-repo/SECURITY.md:11` (published in LevitateOS/releases) points at the same disabled button.
- `docs/website/SECURITY.md:9` says "for this repository" but names LevitateOS/LevitateOS.
- The standalone Recipe (recipe-pm 0.2.0, installed on other distros by `levitateos.org/recipe/install.sh`) has no `SECURITY.md` in `tools/recipe`.
- The website has no `/.well-known/security.txt` (`docs/website/public/` has none). There is no e-mail contact anywhere, so someone without a GitHub account cannot report privately.
- The footer's "Security" link goes to `SECURITY.md` on `blob/master` (`docs/website/src/components/layout/Footer.astro:90`).
- Runbook step 1 in `docs/release-readiness.md:36` ("enable private vulnerability reporting") was never done.

### LEV-16: the release notes leave out known limits

`docs/website/src/releases/levitateos-1.0.ts:27-35` lists seven limits. It leaves out five facts that were true at release:

| Missing limit | Evidence | Fix topic |
|---|---|---|
| On A/B, `/etc` is read-only: Wi-Fi, passwords, time zone and printers cannot be saved | `tools/recinit/templates/init_installed.template:140-185` | 01 |
| No CPU microcode | `distro/variants/levitate/distro.toml:175-177` | 18 |
| Passwordless guest login on by default | `tools/reclogin/src/config.rs:34` | 10 |
| No swap and no zram | `tools/recpart/src/plan.rs:52` | 17 |
| Only 13 locales can be chosen | `distro/variants/levitate/distro.toml:145-169` | 20 |

`acornos-1.0.ts:27-37` has the same gaps: read-only `/etc`, microcode (`acorn/distro.toml:136-140`), guest, and no swap (on OpenRC the `swap` service is never enabled, ACO-12). It also has the false update claim at `:24`, which is ACO-07 and belongs to topic 03.

The download page shows the same `limits` array (`DownloadPage.astro:154-156`), so the gap is on both pages. The `ReleaseNotes` type (`docs/website/src/releases/types.ts:1-15`) has free-text `tested` and `limits` arrays. Nothing ties a "tested" line to a test run.

### X-08: the update docs contradict the notes, and there is no procedure

- `docs/content/src/content/04-architecture/03-atomic-updates.ts:57` says updates "are written and have not been built or run yet". `05-rec-tooling/03-recab.ts:38` says `recab update` is "written, not run yet". The release notes say the update was verified (`levitateos-1.0.ts:24`).
- **Correction to the audit (it agrees with topic 03):** the release notes are the wrong side, not the docs. No committed scenario runs an update. `distro/contract/src/registry.rs:135-146` lists 10 scenarios and none of them is an update. The LevitateOS 1.0 to 1.1 result in `docs/release-readiness.md:22` was one manual run against a hand-built 1.1. `tools/recab/README.md:65` and `tools/recupdate/README.md` ("Not done") still say these paths never ran. For AcornOS no update ever ran.
- The only update guidance is the paragraph at `03-atomic-updates.ts:53-57`. It has no steps, says nothing about an interrupted update or going back, and does not describe the desktop way (the Updater app on mutable installs, `tools/gui/updater`, never run: `tools/gui/updater/README.md:80-84`).

### LEV-20 and ACO-19: privacy page omissions

- `docs/website/src/components/pages/PrivacyPage.astro:25,37` and `DownloadPage.astro:195` say "zero telemetry". That is true: no usage data is sent. But the page does not list the connections the system makes on its own:
  - **Release check:** `recupdate notice` runs daily, from a systemd timer on LevitateOS (`tools/recupdate/dist/recupdate-notice.timer:5`, enabled at `distro/builder/os-recipes/install-tools.rhai:211-213`) and from `/etc/periodic/daily/recupdate-notice` on AcornOS (`install-tools.rhai:181`). It fetches `https://raw.githubusercontent.com/LevitateOS/releases/main/channels/<os>/stable.json` and `.sig` (`tools/recupdate/src/release.rs:129-133`, `:186-194`) with User-Agent `recupdate` (`src/net.rs:14`). GitHub sees the IP address, the time and the OS id in the path. Nothing else is sent.
  - **Time sync:** chrony uses `2.fedora.pool.ntp.org` on LevitateOS and `pool.ntp.org` on AcornOS (`etc/chrony.conf` in the built trees). The page does not mention it.
  - Nothing else runs without being asked. No NetworkManager connectivity-check package is in the pins. Firefox telemetry, studies and app update are off by policy (`recipes/firefox.rhai:73`). Recipe and the apps fetch the catalog only when the user acts.
- The page gives no way to turn the release check off. On A/B 1.0 systems the usual ways write `/etc`, which is read-only (topic 01).
- **ACO-19, wider than the audit says:** the shippibility.com badge image is loaded on `/`, `/acorn/` and `/recipe/`, not only on `/acorn/` (`Footer.astro:16-33,72`; `src/pages/index.astro:5`, `src/pages/acorn/index.astro:5`, `src/pages/recipe.astro:5`). It is a third-party request that sends each visitor's IP address to shippibility.com. The privacy page says "No advertising or cross-site tracking" and mentions only statsfor, Cloudflare and GitHub.

### ACO-17: the home page promises automatic fallback

`HomePage.astro:89` says "If the other root fails to finish starting, the machine boots the previous working root again". `:159` says much the same. Today:
- a startup that reaches the init's emergency state, or does not finish within 30 minutes, reboots into the default (`tools/recab/src/init_system.rs:25`, REQ-6 `tools/recab/REQUIREMENTS.md:48-56`);
- a kernel panic reboots after 10 s (`panic=10`);
- a failure inside the initramfs waits at a shell (RAB-02; topic 14 fixes this with `rd.emergency=reboot` on trial entries);
- a kernel that hangs without panicking needs a power cycle (topic 14, D6, deferred).

After any manual restart the one-time pick has been used up (`tools/recab/src/boot.rs:6-9`), so the default root starts. The fallback is real, but "by itself" is not always true.

### ACO-18: comments that contradict the code

- `distro/variants/acorn/distro.toml:192-194` says the XLibre server "itself is not installed by any recipe yet". `recipes/xlibre.rhai:13-17,40-45` installs it from the `display-server` prebuilt, and `xlibre` is in the default set (`distro.toml:182`).
- `docs/desktop-todo.md:39` says "AcornOS leaves NVIDIA's firmware out on purpose". `distro.toml:138-139,162` lists `linux-firmware-nvidia`, and `desktop-todo.md:246` marks it done.

### ACO-20: os-release fields and Alpine files

- The builder writes `HOME_URL` only when the contract has `identity.home_url` (`distro/builder/src/pipeline/source.rs:38-53`). `distro/variants/acorn/distro.toml` has none, so AcornOS gets no `HOME_URL`. The contract has no field at all for `BUG_REPORT_URL` or `SUPPORT_URL` (`distro/contract/src/schema.rs:30-33`), so **LevitateOS lacks them too**. The built LevitateOS `usr/lib/os-release` has `HOME_URL` and nothing more.
- The built AcornOS tree keeps `/etc/alpine-release` (`3.24.4`) and `/etc/secfixes.d/alpine` from the `alpine-release` package (`acorn/distro.toml:85`). `/etc/issue` and `/etc/os-release` are already ours (`installed-system.rhai:249-255`).

### REC-41: the Firefox bookmark is hard-coded

`recipes/firefox.rhai:79` always adds a toolbar bookmark titled "LevitateOS" that points to `https://levitateos.org`. The homepage policy next to it already reads `os.home_url` (`:75-77`). For AcornOS, `os.home_url` is `""` (`recipes/os-facts.rhai:12`, generated by `xtask/src/tasks/groups.rs:1762-1774`), because of ACO-20. So AcornOS Firefox gets a LevitateOS bookmark and no homepage.

### OS-43: release docs and the GitHub release body

- `docs/release-readiness.md:30` says "Runbook steps 2 is done; 3 to 5 are open". That is wrong for step 3: `SECURITY.md` is in LevitateOS/releases. It is wrong for step 4: `docs/website/src/data/releases.json` is committed with both releases. Step 5 was half done: the old release is renamed "Boot to shell (superseded, old design)" but is still listed as a pre-release. Step 1 is open: PVR is off. The key backup is topic 02's.
- `docs/release-engineering.md:4` says "Nothing here is built". recupdate, `recab update`, `release publish` and the channel all exist, and 1.0 is published.
- `xtask/src/tasks/release.rs:593` creates the GitHub release with `--notes "Release <tag>"`. `gh release view levitateos-1` shows the body `Release levitateos-1`: no notes, no limits, no checksum, no link.

### REC-33: Recipe's CI doc describes things that do not exist

`tools/recipe/docs/ci.md:6-8` names the pin `eea341c6…`. The workflow uses `00996159…` (`tools/recipe/.github/workflows/ci.yml:15,22`). `ci.md:67-69` describes `publish_release` and `version_bump` dispatch inputs. `workflow_dispatch` has no inputs (`ci.yml:8`). Recipe is released locally with `cargo xtask release recipe --publish` (`xtask/src/tasks/recipe_release.rs:37`).

### REC-42: the AI-tools table is stale

The table in `docs/recipe-catalog.md` section 5 is wrong in three places:
- It marks `antigravity` as not done. `recipes/antigravity.rhai` exists (2.31.2, glibc, carries its own runtime).
- It shows `opencode` as "glibc (musl build recorded)". The recipe has both C libraries: `libc: ["glibc", "musl"]` (`opencode.rhai:19`).
- It shows `claude-code` the same way. That recipe also has both (`claude-code.rhai:25`).

The verifier was right that the table is stale. Its note about the recipe-gui README was also right: that README is accurate.

## Constraints and prior decisions

- The OS must not call AI models. No text here adds one.
- Text gives facts and the way forward. Every gate added here has an override.
- No compatibility layers for unreleased formats. The release-notes data format may change in place. LevitateOS 1.0 and AcornOS 1.0 are published and installed systems exist. Website and docs changes reach readers on the next deploy. Changes inside the system reach 1.0 machines only through an update or a reinstall.
- CI is quick checks only. Checks added here read files. They do not build or boot anything.
- Owner rules from memory that apply here:
  - "never suggest rebuilding the ISO as proof";
  - "Recipe never asks an AI";
  - the AcornOS small-and-strict rule: no `ID_LIKE` that would invite glibc or Alpine-repo assumptions.
- Topic 03 already owns the ACO-07 sentence, the update scenario (`ScenarioId::Update`), `SUPPORT_END` and the `security` field of the release notes. This design takes those as given and does not redo them.
- Topic 15 owns the notice job (hourly on OpenRC, privilege drop, `recupdate status`). The off switch added here must be honoured by its job.

## Options considered

1. **Fix each sentence by hand.** This is cheap and fixes today's findings. Rejected as the whole answer: it is how the drift happened. LEV-16, ACO-07 and X-08 are hand-written claims that went stale within days. The one-off text fixes are still part of the design.
2. **Generate all public claims from the code** (limits read from `distro.toml`, and so on). Rejected. Most limits are judgements ("Real-hardware Wi-Fi unverified"), not values in the code.
3. **One data file per release, with "tested" generated from run manifests and limits given stable ids** (chosen). Evidence already exists. Each scenario run writes `run-manifest.json` with `status`, `evidence`, `install_mode` and the release run it used (`distro/contract/src/runs.rs:117-147`). For example, `.artifacts/out/levitate/scenarios/install/*/run-manifest.json` names release `A1dxUUdTNMkuVDDA`, the published 1.0 build. "Tested" can then list only what a recorded run proved. A manual run can no longer be dressed up as a test.
4. **Security contact: enable PVR only.** Rejected as the only path: reporters without a GitHub account have no way to report. **E-mail only:** rejected, because PVR gives a private advisory workflow and CVE requests for free. Both are used (D4).
5. **Turning off the daily check: document init commands only** (`systemctl disable`, `chmod -x`). On A/B these need writable `/etc`. On AcornOS a base update replaces `/etc/periodic/...` (topic 15 moves it to `hourly/`), which would undo a `chmod`. **A switch read by recupdate itself** survives both and is one rule for both inits. Chosen, with the init commands documented for 1.0 systems (D3).
6. **Badge: disclose the third-party request instead of removing it.** This is possible, but it would make the privacy page longer to defend a decorative image. Serving the image from this domain removes the request (D5).
7. **ACO-17: add a hardware watchdog now.** Rejected here. Topic 14 D6 defers it. The text is changed to say what happens.

## Design

### 1. One data file per release; "tested" comes from recorded runs

**Location and format.** The notes move from TypeScript to JSON so that the website and `xtask` read the same file:
- `docs/website/src/releases/<os>-<version>.json` replaces `<os>-<version>.ts`;
- `docs/website/src/releases/limits.json` is new.

The website imports JSON natively (`src/lib/releases.ts:50` globs `../releases/*-*.json` instead).

```json
// levitateos-1.0.json
{
  "os": "levitateos", "version": "1.0",
  "what": ["..."], "contents": ["..."], "install": ["..."],
  "limits": ["preview", "uefi-only", "no-encryption", "vm-only", "nouveau-only",
             "codecs-unrun", "network-for-desktop",
             "etc-readonly-ab", "no-microcode", "guest-on", "no-swap", "locales-13",
             "update-manual-once", "daily-check"],
  "added_after_release": { "2026-12-08": ["etc-readonly-ab", "no-microcode", "guest-on", "no-swap", "locales-13", "update-manual-once", "daily-check"] },
  "security": [],
  "tested_source": "runs",
  "tested": [{"scenario": "install", "mode": "ab", "flavour": "desktop", "run": "A1dzismrYMcZru3b", "finished": "2026-11-18T14:14:45Z"}]
}
```

`tested` and `tested_source` are written by `cargo xtask release site`, never by hand (below). They live in the per-release notes file, not in `src/data/releases.json`. That file holds one entry per OS and `release site` replaces it (`object.insert(os, entry)`, `xtask/src/tasks/release.rs:316-327`), so 1.0's evidence would be gone the day 1.1 is recorded. The notes pages are built from the notes files only (`src/pages/releases/[os]/[version].astro:6-8`), so the evidence sits where the page reads it.

`security` is topic 03's field. `limits.json` maps each id to its text, its OSes and the release that removes it:

```json
{ "no-microcode": { "os": ["levitateos", "acornos"],
    "text": "No CPU microcode is loaded. Real Intel and AMD machines miss microcode security fixes until a release adds it.",
    "fixed_in": { "levitateos": null, "acornos": null } } }
```

Rules:
- A notes file names limits by id only. Text shared by both OSes is written once.
- When topic 18 ships microcode in LevitateOS 1.1, its change sets `fixed_in.levitateos = "1.1"`. The 1.1 notes do not list the id, and the 1.0 page keeps it, because it is still true for 1.0.
- `added_after_release` makes the 1.0 pages show a separate heading, "Known issues found after release (added 8 December 2026)", above the original list. Readers see what changed and when. Nothing is rewritten silently.

**"Tested" is generated.** The free-text `tested` array is removed from the notes file. `cargo xtask release site <distro>` (`xtask/src/tasks/release.rs:259`) already merges the release into `src/data/releases.json`. It gains one step, which writes into `docs/website/src/releases/<os>-<version>.json`:
- It reads every `out/<distro>/scenarios/*/*/run-manifest.json` whose `status` is `success`.
- A run counts when its `inputs` reach this release run **by `run_id`**: directly, or through a successful run that counts. The real manifests show why the walk is needed. Only `install` and `desktop-boot` name the release run (`A1dxUUdTNMkuVDDA`). `test-installed-boot`, `automated-login`, `runtime`, `login` and `other-root` name the install run (`A1dzismrYMcZru3b` or `A1e3nt5dBOetAoH3`) instead.
- It never matches on `release_input`. The hand-made `install/UPDfullAB` and `install/UPDfullM` runs carry `release_input = …/A1dxUUdTNMkuVDDA`, but their `inputs` name only themselves (`run_id` `UPDfullAB`, `UPDfullM`). The walk by `run_id` leaves them out, which is right: they were manual.
- It writes `"tested": [{"scenario", "mode", "flavour", "run", "finished"}]` and `"tested_source": "runs"`, sorted by scenario. A rerun replaces both fields and leaves the rest of the file alone.

The notes page and the download page render it as one sentence:
- "Verified in virtual machines under libvirt on 18 November 2026: install (A/B, mutable), installed boot, automated login, runtime, login, other root, desktop boot";
- then a fixed line from `limits.json` (`vm-only`).

There is no free-text field for "tested", so a manual run cannot appear there. A manual run that matters becomes a limit with honest text instead: `update-manual-once` = "Updating from 1.0 was run once by hand against a test 1.1 and is not part of the automated tests yet". For AcornOS, topic 03's sentence becomes `update-untested`.

**1.0 data now.** 1.0 was published from runs that are still in `.artifacts` (release run ids `A1dxUUdTNMkuVDDA` and `A1e8E8G9C6alXhDL`, `docs/release-readiness.md:26`). Run `release site levitate` and `acorn` with `--dir` on those folders, and the generated list replaces the hand-written line. If the manifests have been pruned (`SCENARIO_RETENTION = 5`, `runs.rs:21`), `release site` refuses: "no recorded scenario runs for release A1dx…; the notes would claim no tests. Pass --tested-from FILE with a hand-checked list, or rerun the scenarios against this build". The `--tested-from` file is copied into the notes file with `"tested_source": "hand-checked"`, and the page says "(checked by hand from the run logs)".

**GitHub release body from the same data.** `release publish` stops writing `--notes "Release <tag>"` (`release.rs:593`). It renders Markdown from:
- the notes JSON (what, contents, install);
- the limits by id;
- `tested`;
- the ISO SHA-512;
- the link to `/releases/<os>/<version>/`.

It passes the result with `--notes-file`, and with `gh release edit --notes-file` when the release already exists. So a rerun refreshes the body. With no notes file for (os, version), publish refuses: "no release notes at docs/website/src/releases/acornos-1.1.json; write them, or pass --notes-file FILE". `release publish --notes-only` updates only the body. That is how levitateos-1 and acornos-1 get real bodies now (D10).

### 2. The 1.0 errata (LEV-16)

New limit ids with text, all added to both 1.0 pages under "Known issues found after release". Each text names the workaround or says there is none:

| id | OS | Text (short) |
|---|---|---|
| `etc-readonly-ab` | both | "On the default A/B install, `/etc` is read-only. Wi-Fi networks, passwords, users, printers, time zone and hostname cannot be saved from the running system. To make a lasting change: run `recab copy` first, so the other root is a copy of the running system; make the change under `/run/recab/other`; run `recab boot-other`; restart. Once that root finishes starting it is the default, and later `recab copy` and `recab update` carry the change forward. Skip `recab copy` and you start the older system you came from, without your newer changes. A release update writes the system's own files in `/etc` again, so a change to one of those (for example a service the system enables) may come back; check after updating. A mutable install does not have this limit." |
| `no-microcode` | both | as above |
| `guest-on` | both | "A guest login without a password is on by default. Turn it off with `guest = off` in `/etc/reclogin.conf` (on A/B: in the other root)." The guest polkit defect (LEV-02) gets its own advisory from topic 10. |
| `no-swap` | levitateos | "No swap and no zram are set up." |
| `no-swap` | acornos | "No swap and no zram are set up, and swap entries in `/etc/fstab` are not activated." This uses per-OS text, which `limits.json` allows. |
| `locales-13` | levitateos | "The installer offers 13 locales. Polish, Japanese, Chinese, Korean, Turkish and Danish are not among them." |
| `update-manual-once` / `update-untested` | L / A | see §1 |
| `daily-check` | both | "Once a day the system asks GitHub whether a newer release exists. It sends nothing about you; see Privacy for what is sent and how to turn it off." |

Why the A/B steps start with `recab copy`: after a swap the other root is the root you came from (`tools/recab/README.md:24-27`), so it can be the previous release or a state from before the last Recipe change. `recab copy` makes it a copy of the booted root (`tools/recab/src/update.rs:6-8`), and `recab update` starts with the same copy, so both carry a change forward once it is in the booted root. Base files under `/etc` are base members, and `apply-release` writes them again on an update. Only the machine files in `tools/recipe/src/release.rs:63-78` are exempt. The timer's wants link (`install-tools.rhai:209-212`), the AcornOS periodic script (`:180`) and `etc/chrony.conf` are base files, so an update can undo a change to them.

Each owning topic (01, 10, 17, 18, 20, 03) sets `fixed_in` when its change ships. That is listed in their "Changes by component" through the dependency below, not by editing their design notes.

### 3. Privacy page: what the system connects to by itself (LEV-20, ACO-19)

`PrivacyPage.astro` gets a new section after "The operating systems", called "Connections the system makes by itself". It has one row per connection: what is sent, to whom, when, and how to turn it off. The text says "zero telemetry" stays true and explains why these connections are not telemetry.

| Connection | Sent | To | When | Turn off |
|---|---|---|---|---|
| Release check | an HTTPS request for one public file, with User-Agent `recupdate`; GitHub sees your IP address and the time | raw.githubusercontent.com (GitHub) | once a day | `check = off` in `/etc/recupdate.conf` (new, §4); on 1.0 systems, the commands in §4 |
| Time sync | NTP queries | `2.fedora.pool.ntp.org` (LevitateOS), `pool.ntp.org` (AcornOS) | continuously while online | set your own `server` lines in `/etc/chrony.conf`; on A/B 1.0, through the other root as in `etc-readonly-ab`; a release update may restore the file |
| Firefox start page (desktop) | an ordinary page visit, counted cookieless like any visit (see "How this website counts visits") | levitateos.org (LevitateOS 1.0; AcornOS 1.0 has none, `os.home_url` is empty) | each time Firefox starts | set another home page in Firefox's settings |
| Firefox's own services (desktop) | requests Firefox makes on any system: safe-browsing lists, security and blocklist updates, captive-portal detection | Mozilla (and Google for safe-browsing lists) | while Firefox runs | Firefox's settings; telemetry, studies and app updates are already off by policy (`recipes/firefox.rhai:73`) |
| Anything else | nothing until you act: Recipe fetches its catalog, and updates download releases, only when you ask | GitHub, the package mirrors a recipe names | on request | — |

Evidence for the Firefox rows: the homepage policy comes from `os.home_url` with `StartPage: homepage` (`recipes/firefox.rhai:75-77`), and the site counts visits with statsfor (`docs/website/src/layouts/BaseLayout.astro:112`). The policy file turns off telemetry, studies and app update only. Nothing turns off Mozilla's other background services.

`DownloadPage.astro:195` "includes zero telemetry" links to this section.

The page's summary line is "Our operating systems send us nothing about you" (`PrivacyPage.astro:18`). With the Firefox start page that is not exact: on LevitateOS 1.0 desktops each browser start is a counted visit to our site. The line becomes "Our operating systems send us no usage data." The section says plainly that GitHub, the NTP pools and Mozilla see the IP address, and that the start page is a counted visit. With D14 as recommended, the next release drops the homepage policy. The start-page row then reads "LevitateOS 1.0 only; later releases keep the site as a bookmark and open no page by themselves". If the owner keeps the homepage instead, the row stays for every release, and AcornOS gains it with D7.

**The table must match the code.** One quick check, run by `cargo xtask check` (`xtask/src/tasks/check.rs`), where the submodules are checked out. It is a step of the sweep, not a website script, because the website repository's own CI (`docs/website/.github/workflows/ci.yml`, bun-ci) has no `tools/recupdate` or `recipes` checkout:
- it reads the channel host from `tools/recupdate/src/release.rs` and the `home_url` values from both `distro.toml` files (the Firefox start page);
- it fails when one of those hosts is missing from `PrivacyPage.astro`. The message is "the system now contacts <host> by itself (<file>); add it to the privacy page's connections table".

The NTP pools come from the distribution packages' default `chrony.conf`, which is not in the repository, so the check cannot read them. They are listed by hand. It is optional; see D12.

**Badge.** Copy the three SVGs into `docs/website/public/brand/shippibility/` and point `Footer.astro:20,25,30` `src` at them. The link stays. The page then loads nothing from shippibility.com. If shippibility needs its own image to count the badge (check with its `check_badge`), keep the remote image and add a row to the "Third-party hosting" section instead: "The home pages show a badge image loaded from shippibility.com, which sees your IP address" (D5).

### 4. Turning the release check off: one switch (LEV-20)

- **New file** `/etc/recupdate.conf`, written by no one by default, with one key: `check = on | off` (default `on`).
- `recupdate notice` reads it first. If it says `off`, it prints "recupdate: automatic checks are off (/etc/recupdate.conf: check = off)" on stderr and exits 0, with no network. A malformed file is a fault of this machine and exits 1, naming the line, the same class as `check.rs:91-94`.
- `recupdate check` (a person asking) ignores the switch. That is the override.
- `recupdate check --json` and topic 15's `recupdate status --json` gain `"automatic": false`. The Updater and Recab apps then show "Automatic checks are off" instead of a stale "last checked".
- Topic 15's hourly job and age gate run the same `notice` command, so they honour the switch without more code.
- **Why a file and not the timer:** it survives a base replace on AcornOS, where the periodic script is replaced (topic 15). It is the same on both inits. Once topic 01 makes `/etc` writable on A/B, it is one edit on every install.

**For 1.0 systems, until then** (in the privacy page, the new updating docs page and the `daily-check` limit text):
- LevitateOS mutable: `systemctl disable --now recupdate-notice.timer`. A release update writes the timer's wants link again (it is a base file, `install-tools.rhai:209-212`), so check after updating.
- LevitateOS A/B, for this boot only: `systemctl mask --runtime --now recupdate-notice.timer`. It writes `/run`, so it works with read-only `/etc`.
- LevitateOS A/B, lasting: `recab copy`, then `systemctl --root=/run/recab/other disable recupdate-notice.timer`, then `recab boot-other` and restart. Once that root finishes starting, later `recab copy` and `recab update` carry the change forward. A release update writes the wants link again, so check after updating.
- AcornOS mutable: `chmod -x /etc/periodic/daily/recupdate-notice`. BusyBox `run-parts` skips files that are not executable. A release update writes the script again with its execute bit, so check after updating.
- AcornOS A/B: `recab copy`, then the same `chmod` under `/run/recab/other`, then `recab boot-other` and restart. The same update note applies.

`/etc/recupdate.conf` is not a base file, so `apply-release` leaves it alone, and `recab copy` carries it. That is why the switch, not these commands, is the lasting answer.

### 5. Security reporting that works (OS-09)

1. **Owner action now (O):**
   - `gh api -X PUT repos/LevitateOS/LevitateOS/private-vulnerability-reporting` (or Settings > Security > Private vulnerability reporting);
   - the same for `LevitateOS/recipe`, because standalone Recipe is installed on other distros and reporters will look there.

   The other repositories keep it off. Their `SECURITY.md`, or the org-level one, sends people to LevitateOS/LevitateOS.
2. **E-mail fallback (D4):** `security@levitateos.org`, forwarded by Cloudflare Email Routing to the owner. The site is already on Cloudflare (`PrivacyPage.astro:41`). `SECURITY.md` names both ways: "GitHub's private reporting (Security tab > Report a vulnerability), or e-mail security@levitateos.org".
3. **`security.txt`:** new `docs/website/public/.well-known/security.txt` (RFC 9116):

   ```
   Contact: https://github.com/LevitateOS/LevitateOS/security/advisories/new
   Contact: mailto:security@levitateos.org
   Expires: 2027-12-01T00:00:00Z
   Policy: https://github.com/LevitateOS/LevitateOS/blob/master/SECURITY.md
   Preferred-Languages: en
   ```

   `_headers` gets `/.well-known/security.txt  Content-Type: text/plain; charset=utf-8`. The existing `/*.txt` rule already covers it, so this is listed only to check.
4. **`SECURITY.md` texts:**
   - fix `docs/website/SECURITY.md:9` ("for LevitateOS/LevitateOS", not "this repository");
   - add `tools/recipe/SECURITY.md`. It covers the standalone release: supported = the newest recipe-pm release, report through the recipe repository's PVR or the e-mail;
   - update `docs/releases-repo/SECURITY.md` and copy it to LevitateOS/releases (O).
5. **Gate in `release publish`:** before uploading, it runs `gh api repos/LevitateOS/LevitateOS/private-vulnerability-reporting`. If `enabled` is false, it refuses: "private vulnerability reporting is off on LevitateOS/LevitateOS, so SECURITY.md sends reporters to a button that does not exist. Turn it on (Settings > Security), or pass --no-security-contact-check." It also refuses when `security.txt`'s `Expires` is less than 30 days away, with the same override.
6. **Quick check** (`check:truth`, §1): `security.txt` exists and parses. Within 60 days of `Expires` it prints a warning: "security.txt expires on <date>; move Expires forward a year". It fails only once `Expires` has passed. A push that changes something else is not failed by the calendar before the file is actually stale. The stricter 30-day rule stays in the `release publish` gate (item 5), with its override.

### 6. Public docs: updating, and the fallback promise (X-08, ACO-17)

- **New docs page** `docs/content/src/content/01-getting-started/08-updating.ts`, slug `updating`, title "Updating your system". `08-troubleshooting.ts` becomes `09-`. The page builds commands per distro with `d`, as `07-post-installation.ts` does. Sections:
  1. **Status, generated from the same evidence as §1:**
     - LevitateOS: "run once by hand from 1.0 to a test 1.1; not in the automated tests yet";
     - AcornOS: "never run; you may need to reinstall to move to a newer release".

     When topic 03's `update` scenario passes, `release site` records it in `tested`, and the status line comes from there.
  2. **How you learn about a release:** the daily check and the desktop notice; `recupdate check` to ask now; how to turn it off (link to Privacy §4).
  3. **A/B:** `recab update`, then restart. It explains what "finishes starting" means and what happens if the new root does not start (see the ACO-17 text below). It ends with going back: until you run `recab copy` or another update, the previous root is the other root. Pick it once with `recab boot-other`, and it becomes the default again when it finishes starting.
  4. **Mutable:**
     - `recupdate apply`, or the Updater app (marked "not yet tested", OS-14);
     - an interrupted update is finished by running `recupdate apply` again (`tools/recupdate/README.md:18-21`);
     - there is no full rollback, only the previous kernel's boot entry; topic 15 owns this.
  5. **Software you installed:** `recipe update`.
- **Status lines:** `03-atomic-updates.ts:57` and `03-recab.ts:38` drop "written and have not been built or run yet". They link to the new page's status section, so the status is written in one place.
- **ACO-17 wording** for `HomePage.astro:89` and the same idea at `:159`: "If the other root fails to start, the computer goes back to the root that last started: by itself after a crash, or when startup does not finish within 30 minutes. If it stops at an error screen or freezes, restart it, and the previous root starts. A root that finishes starting with some services failed still becomes the default; to go back, run `recab boot-other` and restart." The last sentence is needed because a degraded startup counts as finished (`tools/recab/src/init_system.rs:68`, `:268` maps `degraded` to `Failed`; `src/ab.rs:307` makes `Running | Failed` the default). This is true today and stays true after topic 14. A watchdog stays deferred (D11).
- **The "error screen" clause stays even after topic 14.** Topic 14's `rd.emergency=reboot` is written by recab into trial entries. recab is not in `base.tar.zst`: recsetup's A/B step copies it from the live medium (`tools/recstrap/src/bin/recsetup/plan.rs:20-22`), a mutable install has none (`testing/install-tests/README.md:72-74`), and `recab update` runs the recab already on the machine. So a 1.0 A/B machine keeps 1.0 recab after any number of updates, and its trial entries still stop at the initramfs shell. The home page speaks to those machines too. The clause can go only once a release ships a way to deliver recab, or once no 1.0 A/B install is supported.
- `tools/recab/REQUIREMENTS.md` and the README already state the hang. Topic 24 owns RAB-12.

### 7. os-release and Firefox (ACO-20, REC-41)

- **Contract:** `identity` gains `bug_report_url: Option<String>` and `support_url: Option<String>` next to `home_url` (`distro/contract/src/schema.rs:30-33`). `validate.rs` requires `https://` for all three when present. This is the same schema bump as topic 03's `[support]`: one bump, no dual form.
- **Values:**
  - LevitateOS:
    - `home_url = "https://levitateos.org"` (already set);
    - `bug_report_url = "https://github.com/LevitateOS/LevitateOS/issues"`;
    - `support_url = "https://levitateos.org/docs/troubleshooting/"`.
  - AcornOS:
    - `home_url = "https://levitateos.org/acorn/"`;
    - the same `bug_report_url`;
    - `support_url = "https://levitateos.org/acorn/docs/troubleshooting/"`.
- **Builder:** `source.rs:38-53` writes `BUG_REPORT_URL=` and `SUPPORT_URL=` the same way as `HOME_URL`. Topic 03 adds `SUPPORT_END` in the same function.
- **Alpine files (D6):** keep `/etc/alpine-release` and `/etc/secfixes.d/alpine`. They are true: the userland is Alpine 3.24 packages. They help when a bug is reported upstream. No tool of ours reads them. Do not add `ID_LIKE=alpine`. Scripts that see it would assume Alpine's repositories and `apk add` against the live mirror, which breaks AcornOS's pinned set. The AcornOS notes' "what" text already names Alpine 3.24 (`acornos-1.0.ts:7`).
- **Firefox:** `firefox.rhai:79` becomes

  ```
  if os.home_url != "" {
      policies += "    \"Bookmarks\": [{\"Title\": \"" + os.name + "\", \"URL\": \"" + os.home_url + "\", \"Placement\": \"toolbar\"}],\n";
  }
  ```

  `os.name` and `os.home_url` come from `os-facts.rhai`. `cargo xtask base groups` regenerates that file from the contract (`groups.rs:1762-1774`), so AcornOS gets an "AcornOS" bookmark to `/acorn/`. Whether the homepage policy at `:75-77` stays is D14; if it stays, AcornOS gains the start page too. An OS without a website gets no bookmark.
- `os-facts.rhai` is generated, so no hand edit. The facts' JSON escaping (`quote`) already covers names.

### 8. Internal docs that contradict the code (ACO-18, OS-43, REC-33, REC-42)

Plain text fixes. One rule from now on: **a doc points to the file that holds a value and does not copy the value.** That removes REC-33's class of drift.

- `distro/variants/acorn/distro.toml:192-194`: "The xlibre group recipe installs the server from the `display-server` prebuilt together with its run-time packages." Drop "not installed by any recipe yet".
- `docs/desktop-todo.md:39`: "NVIDIA's firmware is in both base locks, for nouveau (see below)." This matches `:246`.
- `docs/release-readiness.md`:
  - status line `:30`: step 2 done 2026-11-18; step 3 done (SECURITY.md in LevitateOS/releases); step 4 done (releases.json committed, site deployed: owner confirms the deploy date); step 5 renamed, not removed (D13);
  - step 1 split into PVR (open, this topic) and key backup (open, topic 02);
  - `:22`: the 1.0 to 1.1 sentence says "one manual run" (topic 03's correction).
- `docs/release-engineering.md:4`: "Built and published: LevitateOS 1.0 and AcornOS 1.0 (2026-11-18). Never run by an automated test: `recab update`, `recupdate apply`, the Updater (topics 03, 15)."
- `tools/recipe/docs/ci.md`:
  - `:6-8` becomes "Shared workflow definitions are pinned to a superproject commit in `.github/workflows/ci.yml` (`uses: …@<sha>`)", with no SHA in the doc;
  - `:67-70` becomes "CI never publishes. A release is made on the owner's machine with `cargo xtask release recipe --publish` (superproject `xtask/src/tasks/recipe_release.rs`). Manual dispatch runs `managed-integration`; it takes no inputs."
- `docs/recipe-catalog.md` section 5 (D9):
  - drop the "Done" column;
  - fix the "Upstream build" column (opencode and claude-code: "glibc and musl builds"; antigravity: "2.31.2 Electron tarball, glibc, carries its own runtime");
  - add one line: "What is in the catalog today: `recipe search`, or `recipes/index.json`."

## Changes by component

| File / module | Change |
|---|---|
| `docs/website/src/releases/types.ts` | `ReleaseNotes`: drop free-text `tested`; `limits: string[]` holds ids; add `added_after_release: Record<date, id[]>`; keep topic 03's `security`. Add a `Limit` type for `limits.json`. |
| `docs/website/src/releases/levitateos-1.0.ts`, `acornos-1.0.ts` | Replaced by `.json` files with the same text, limit ids and the 1.0 errata (§1, §2). |
| `docs/website/src/releases/limits.json` (new) | Every limit's text per OS, and `fixed_in`. |
| `docs/website/src/lib/releases.ts:50-56` | Glob the JSON; resolve limit ids for an (os, version); `ReleaseNotes` gains `tested: {scenario, mode?, flavour?, run, finished}[]` and `tested_source: "runs" \| "hand-checked"`, read from the notes file (not from `releases.json`). |
| `docs/website/src/components/pages/ReleaseNotesPage.astro`, `DownloadPage.astro:140-160,195` | Render generated "tested"; "Known issues found after release" block; link "zero telemetry" to the privacy section. |
| `docs/website/src/components/pages/PrivacyPage.astro` | New "Connections the system makes by itself" section; badge sentence only if D5 keeps the remote image. |
| `docs/website/src/components/layout/Footer.astro:16-33` | Badge `src` from `/brand/shippibility/*.svg`. |
| `docs/website/public/brand/shippibility/` (new) | Three SVG copies. |
| `docs/website/public/.well-known/security.txt` (new) | §5. |
| `docs/website/src/components/pages/HomePage.astro:89,159` | ACO-17 wording. |
| `docs/website/SECURITY.md`, `SECURITY.md`, `docs/releases-repo/SECURITY.md` | Two contact ways; "this repository" fixed. |
| `tools/recipe/SECURITY.md` (new) | Standalone Recipe policy and contact. |
| `docs/website/package.json` + `scripts/check-truth.ts` (new) | `bun run check:truth`: every release in `releases.json` has a notes file; every limit id resolves for its OS; every notes file has a non-empty `tested` and a `tested_source`; `security.txt` parses, warns within 60 days of `Expires`, fails once it has passed. Reads only files inside `docs/website`, so it also runs in the website repository. |
| `xtask/src/tasks/check.rs:11` | Add `check:truth` to `PACKAGE_SCRIPTS`, so `cargo xtask check` (the superproject CI job, `.github/workflows/ci.yml:28-58`) runs it for the website. The superproject CI has no separate website job; this is the existing front door. |
| `xtask/src/tasks/check.rs` (new step) | Optional privacy-host step (D12): channel host from `tools/recupdate/src/release.rs` and `home_url` from both `distro.toml` files must appear in `PrivacyPage.astro`. |
| `xtask/src/tasks/release.rs` `site` (`:259`) | Collect `tested` by a walk over run manifests by `run_id` (directly or through a counted run; never `release_input`); write it into the notes JSON, not `releases.json`; `--tested-from FILE`; refuse when empty. |
| `xtask/src/tasks/release.rs` `publish`/`upload` (`:165`, `:577-600`) | Body rendered from notes JSON + limits + tested + SHA-512 + link; `--notes-file`, `--notes-only`; `gh release edit` on rerun; PVR and `security.txt` gate with `--no-security-contact-check`. |
| `distro/contract/src/schema.rs:30-33`, `validate.rs` | `bug_report_url`, `support_url` (one schema bump with topic 03). |
| `distro/builder/src/pipeline/source.rs:38-53` | Write `BUG_REPORT_URL`, `SUPPORT_URL`. |
| `distro/variants/levitate/distro.toml`, `acorn/distro.toml` | URL values; Acorn `home_url`; ACO-18 comment at `:192-194`. |
| `xtask/src/tasks/groups.rs:1762-1774` → `recipes/os-facts.rhai` | Regenerated (Acorn `home_url`). No code change. |
| `recipes/firefox.rhai:79` | Bookmark from `os.name` / `os.home_url`, only when `home_url` is set. |
| `tools/recupdate/src/check.rs` (`notice`), `src/release.rs` (config reader) | `/etc/recupdate.conf` `check = on\|off`; `"automatic"` in the JSON report. `RECUPDATE_CONFIG` override for tests, like the other overrides (`README.md:142-147`). |
| `tools/recupdate/README.md` | Document the switch; keep "Not done" accurate. |
| `tools/gui/kit/release.cpp` | Show "Automatic checks are off" when `automatic` is false. The Updater gets it through the base; the Recab app does not reach installed A/B machines (see "Installed 1.0 systems"). |
| `recipes/firefox.rhai:75-77` | Homepage policy: kept or dropped per D14. |
| `docs/content/src/content/01-getting-started/08-updating.ts` (new), `08-troubleshooting.ts` → `09-`, `docs/content/src/pages.ts` (titles and slug list) | §6. |
| `docs/content/src/content/04-architecture/03-atomic-updates.ts:57`, `05-rec-tooling/03-recab.ts:38` | Status lines replaced by a link. |
| `docs/desktop-todo.md:39`, `docs/release-readiness.md:22,30,36`, `docs/release-engineering.md:4`, `tools/recipe/docs/ci.md:6-8,67-70`, `docs/recipe-catalog.md` §5 | §8. |

## Installed 1.0 systems

| Change | How it reaches a 1.0 machine |
|---|---|
| Release notes, errata, privacy page, docs updating page, home page wording, `security.txt`, SECURITY.md, badge | Website deploy, and the GitHub release body via `release publish --notes-only` (O). No system change. The 1.0 notes URL in each machine's manifest (`release_notes`, `distro.toml:17`) already points at the page that gains the errata. |
| How to turn off the daily check | Documented commands that work on 1.0 code (§4), including on read-only `/etc` (runtime mask) and through the other root. |
| `/etc/recupdate.conf` switch | Ships in the recupdate of the next release. LevitateOS: through `recab update` / `recupdate apply`, whose path ran once by hand; topic 03's `update` scenario must pass before 1.1 ships. AcornOS: only once topic 03 proves the AcornOS update path. Until then, the `chmod` commands. The 1.0 `notice` ignores an `/etc/recupdate.conf` it does not know, so writing it early does nothing; the docs say so. |
| `BUG_REPORT_URL`, `SUPPORT_URL`, Acorn `HOME_URL` | `usr/lib/os-release` is part of the base, replaced by a release update (same path as above). Nothing to do by hand; no program depends on these fields. |
| Firefox start page row, privacy summary line | Website deploy. The behaviour itself does not change on 1.0 machines unless D14 drops the homepage policy; then it changes with the next release's firefox group recipe. |
| Firefox bookmark | The firefox group recipe of the next release, applied by `apply-release`. On AcornOS 1.0 the "LevitateOS" toolbar bookmark stays until then; the user can delete it in Firefox. Policy bookmarks are only added, so deleting it is a user choice that may be redone at the next start: the errata do not promise either way. |
| "Automatic checks are off" in the Recab app | **Does not reach 1.0 A/B machines.** recab and `recab-gui` are not in `base.tar.zst`: recsetup's A/B step copies them from the live medium (`tools/recstrap/src/bin/recsetup/plan.rs:20-22`, `distro/contract/src/schema.rs:289-295`), and `apply-release` never writes `usr/lib/recab/` (`tools/recipe/src/release.rs:25`). An update leaves the 1.0 Recab app in place, and it keeps showing "last checked" after the switch is set. A reinstall from a newer ISO is the only way to a newer recab today. No topic yet designs delivering recab through an update; the docs updating page says so. The Updater app (mutable installs) is in the base and gets the line with the update. |
| ACO-17 "error screen" clause | Stays on the home page, because 1.0 A/B machines keep 1.0 recab (row above), so topic 14's trial-entry change never reaches them. |
| Internal docs and comments | Repository only. |

## Verification

- **Quick check `bun run check:truth`** (new, run by `cargo xtask check`): fails on a released version without notes, a limit id with no text for that OS, a notes file with an empty `tested`, or an expired `security.txt`; warns within 60 days. Prove it fails first:
  - remove `no-microcode`'s text from a copy and run it;
  - set `Expires` to yesterday and run it (fails); set it to next month (warns, passes).
- **Privacy-host step (if D12):** add a made-up host to a copy of `release.rs`'s channel URL; `cargo xtask check` names it and fails.
- **Website build** (`bun run build` in `docs/website`, local, as today): the 1.0 pages show the generated tested sentence, the "Known issues found after release" block, and the privacy connections table. The built HTML of `/`, `/acorn/` and `/recipe/` contains no `shippibility.com/badge-directory` `src` (if D5 is accepted). `/.well-known/security.txt` is in `dist/`.
- **`cargo xtask release site levitate --dir .artifacts/out/levitate/releases/release/A1dxUUdTNMkuVDDA`** writes `tested` into `levitateos-1.0.json`. Check against today's manifests: the list holds install, desktop-boot, test-installed-boot, automated-login, runtime, login and other-root, and does not hold `UPDfullAB` or `UPDfullM`. Fail-before: the direct-input rule alone yields only install and desktop-boot. `releases.json` keeps no `tested`. With an empty run folder it refuses with the message in §1.
- **`cargo xtask release publish <distro> --notes-only --dry-run`** prints the Markdown body. With PVR off it refuses, and `--no-security-contact-check` overrides.
- **Owner check after the PVR action:** `gh api repos/LevitateOS/LevitateOS/private-vulnerability-reporting` returns `{"enabled":true}`; the same for `recipe`. Send a test mail to `security@levitateos.org`.
- **`runtime` scenario** (existing, extended), on both OSes and both modes:
  - `/usr/lib/os-release` has `HOME_URL`, `BUG_REPORT_URL` and `SUPPORT_URL`, with the variant's values;
  - on desktop installs, Firefox's `distribution/policies.json` bookmark title equals os-release `NAME`;
  - the off switch, against a local channel. The scenario VMs do reach the internet through passt, whose gateway is also the host's loopback (`testing/install-tests/src/channel.rs:13-14`), so "no route" cannot be the proof. The scenario serves a channel from the host (the same small server `channel.rs` runs) and sets `RECUPDATE_CHANNEL_URL` to it (`tools/recupdate/src/release.rs:130`). With `RECUPDATE_CONFIG` pointing at a temporary file that says `check = off` (so read-only `/etc` on A/B does not matter), `recupdate notice` exits 0 with the "automatic checks are off" line, and the server logs no request. Fail-before inside the same scenario: with the line removed, the server logs one request for `stable.json`.
- **Topic 03's `update` scenario** is the evidence that flips the updating page's status and the `update-manual-once` / `update-untested` limits. This topic adds no update scenario of its own.
- **Docs build** (`docs/content`): the slug `updating` resolves and `docLink("updating", d)` typechecks.

## Owner decisions

- **D1 Release notes as JSON shared by the website and `xtask`, with limits by id and "tested" generated from run manifests.** Recommended: **yes**. It is the only part that stops this class of finding from coming back.
- **D2 Show post-release additions as a dated "Known issues found after release" block on the 1.0 pages** instead of editing the original list. Recommended: **yes**, dated 2026-12-08 or the deploy day.
- **D3 The daily release check stays on by default, disclosed, with a `check = off` switch in `/etc/recupdate.conf`.** Recommended: **yes**. Security notices matter more than one request a day that carries no personal data. Alternative: ask in `system-setup`, which needs an installer change and topic 16's flow.
- **D4 Security contact: PVR on (LevitateOS/LevitateOS and LevitateOS/recipe) plus `security@levitateos.org`.** Recommended: **both**. If no mailbox is wanted, PVR only, and SECURITY.md says a GitHub account is needed.
- **D5 shippibility badge: serve the image from levitateos.org** (keep the link). Recommended: **yes**, provided shippibility still recognises the badge. If not, keep the remote image and disclose it on the privacy page.
- **D6 Keep `/etc/alpine-release` and `/etc/secfixes.d/alpine`, no `ID_LIKE`.** Recommended: **keep, no `ID_LIKE`**.
- **D7 AcornOS `HOME_URL` = `https://levitateos.org/acorn/`**, which also becomes AcornOS Firefox's bookmark and, unless D14 drops it, its start page (a counted visit at each start, disclosed in §3). Recommended: **yes**.
- **D8 `SUPPORT_URL` = the docs troubleshooting page per flavour; `BUG_REPORT_URL` = LevitateOS/LevitateOS issues for both OSes.** Recommended: **yes**.
- **D9 recipe-catalog section 5: drop the "Done" column** rather than generate it. Recommended: **drop**. The catalog itself (`index.json`, `recipe search`) is the status.
- **D10 Replace the GitHub release bodies of `levitateos-1` and `acornos-1` now** with the rendered notes (`release publish --notes-only`). Recommended: **yes**, after D1 is built and the website is deployed.
- **D11 ACO-17: reword now, defer the watchdog** (same as topic 14 D6). Recommended: **yes**.
- **D12 The privacy-host step in `cargo xtask check`** (recupdate's channel host and the `home_url` values against the privacy page; NTP pools stay hand-listed because they come from package defaults). Recommended: **yes**. It is a few lines and catches a new background connection. Skip it if it seems too clever.
- **D13 The old "Boot to shell" v.0.1.0-alpha release:** delete it, or keep it renamed. Recommended: **delete**. It is a different design and confuses people who look for the releases. Runbook step 5 said "retire".
- **D14 Firefox start page.** Keep the homepage policy (the website opens at each browser start and is counted like any visit, disclosed on the privacy page, summary line reworded), or drop it and keep the site as a toolbar bookmark only. Recommended: **drop the homepage, keep the bookmark**. New releases then open no page of ours by themselves, at the cost of one line in `firefox.rhai`, and the release notes stay one click away. The summary line is "send us no usage data" either way, because 1.0 machines keep the start page until they update. Either way, Mozilla's own Firefox services are disclosed.
- **D15 recab delivery to installed A/B machines.** Nothing delivers a newer recab or Recab app through an update (see "Installed 1.0 systems"). This topic only states it and words the public text for it. Recommended: **ask topic 03 or 24 to own it**, and until then say on the updating page that a newer recab needs a reinstall.

## Dependencies and size

- **Needs:**
  - `03-security-update-process`: ACO-07 text, `update` scenario, `SUPPORT_END` and the `security` notes field; one contract schema bump shared with §7;
  - `15-mutable-updates-and-updater`: the notice job honours `check = off`, and `status --json` carries `automatic`;
  - `01-per-machine-state`: makes the switch a one-line edit on A/B.
- **Coordinates with:**
  - `01`, `10`, `17`, `18`, `20`: each sets `fixed_in` in `limits.json` when it ships;
  - `14-ab-rollback-robustness`: ACO-17 text, watchdog deferral;
  - `21-testing-and-ci`: the `check:truth` and privacy-host steps in `cargo xtask check`; the hardware statements;
  - `24-recab-contract-and-testing-hooks`: RAB-12 recab README/REQUIREMENTS status;
  - `02-release-key-and-channel-trust`: runbook step 1 key backup;
  - `08-standalone-recipe-distribution`: `tools/recipe/SECURITY.md`.
- **Unblocks:** honest download and notes pages for every later release. The audit's suggested-order step 3 ("Correct the public claims") can be done in one pass.
- **Size: M.** About half is text. Code: `release site`/`publish` changes in `xtask`, the notes JSON move, one website check script, two os-release fields, the recupdate switch, one recipe line. Owner actions: PVR, the mailbox, release body refresh, deleting the old release.

## Review response

- **Major: the A/B workaround is wrong; `recab copy`/`update` carry the change forward, and the other root may be older.** Accepted. The `etc-readonly-ab` text and the §4 A/B commands now start with `recab copy`, say that later copies and updates keep the change, and say that a release update rewrites base files in `/etc` (`tools/recab/src/update.rs:6-8`, `README.md:24-27`, `tools/recipe/src/release.rs:63-78`). The timer's wants link, the AcornOS periodic script and `chrony.conf` are named as base files that an update restores.
- **Major: `tested` in `releases.json` is lost when 1.1 is recorded.** Accepted. `release site` writes `tested` and `tested_source` into the per-release notes JSON; `releases.json` keeps none (`xtask/src/tasks/release.rs:316-327`, `[version].astro:6-8`). `check:truth` checks the notes files.
- **Major: the run rule finds only runs that name the release run directly.** Accepted. The rule is now a walk by `run_id` through counted runs, never by `release_input`. Checked against today's manifests: downstream scenarios name the install run, and `UPDfullAB`/`UPDfullM` name only themselves, so the walk excludes them. The verification lists the expected set and the fail-before result.
- **Major: the privacy section misses the Firefox start page and Mozilla's services; D7 adds one for AcornOS.** Accepted. Two new rows (`recipes/firefox.rhai:75-77`, `BaseLayout.astro:112`), the summary line becomes "send us no usage data", new **D14** (recommended: drop the homepage policy, keep the bookmark), and D7 is reworded to match.
- **Minor: the superproject CI has no website job.** Accepted. `check:truth` runs through `PACKAGE_SCRIPTS` in `cargo xtask check` (`xtask/src/tasks/check.rs:11`). It reads only website files, so it also works in the website repository. The privacy-host grep moved into `cargo xtask check` as its own step, where the submodules are present. The NTP pools stay hand-listed because they come from package defaults.
- **Minor: scenario VMs do have internet through passt.** Accepted. The off-switch check now serves a local channel through `RECUPDATE_CHANNEL_URL` (`tools/recupdate/src/release.rs:130`). It asserts that no request arrives with `check = off`, and one arrives without it (`testing/install-tests/src/channel.rs:13-14`).
- **Minor: a degraded startup counts as finished.** Accepted. The ACO-17 text adds: a root that finishes with failed services still becomes the default; go back with `recab boot-other` (`init_system.rs:68,268`, `ab.rs:307`).
- **Minor: the 1.0 instructions omit that an update undoes them, and chrony on A/B needs the other root.** Accepted. Every §4 command says "check after updating", and the time-sync row points to the A/B steps and says an update may restore the file.
- **Minor: the `security.txt` Expires check fails pushes by calendar date.** Accepted. The quick check warns within 60 days and fails only once the date has passed. The 30-day refusal stays in `release publish`, with its override.
- **Brief fact: recab ships outside `base.tar.zst`.** Taken in. recab and `recab-gui` reach a machine only through recsetup's A/B step (`recsetup/plan.rs:20-22`, `schema.rs:289-295`, `release.rs:25`). So the Recab app's "Automatic checks are off" line never reaches 1.0 A/B machines, and the ACO-17 "error screen" clause stays. The design says plainly that a reinstall is the only way to get a newer recab today. New **D15** asks topic 03 or 24 to own recab delivery.
- **Uncovered findings:** none listed.
