# Repo licences and trademark check

Findings covered: REC-11 (high), RAB-04 (high), X-10 (low). RDS-02 (high) has the same licence cause and is covered for its licence half only. Its CI half belongs to the desktop-apps CI topic.

## Problem

**Licences (REC-11, RAB-04).** Three public repos that ship code in the images have no licence file:

| Repo (submodule) | Licence file | What it claims |
|---|---|---|
| LevitateOS/desktop-apps (`tools/gui`) | none (`git -C tools/gui ls-files` has no LICENSE/COPYING) | `recipes/rec-apps.rhai:37` declares `license: "MIT OR Apache-2.0"` |
| LevitateOS/recipes (`recipes`) | none | each recipe's `license:` is the *upstream program's* licence, not the recipe file's |
| LevitateOS/tui-root (`tools/tui`) | none at the root. Five nested files: `apps/live-tools/install-docs/{LICENSE,LICENSE-APACHE,LICENSE-MIT}`, and the one-line SPDX files `kit/core/LICENSE` and `kit/install-state/LICENSE` | five `package.json` files say `"(MIT OR Apache-2.0)"` (e.g. `kit/core/package.json:6`) |

**Correction to the audit:** the audit missed `tools/tui`. It has the same defect, and its code ships too: `distro/builder/src/pipeline/sources.rs:42` feeds `tools/tui` into the system part. GitHub reports `licenseInfo: null` for all three repos, and all three are public. Every other submodule has `LICENSE-MIT` + `LICENSE-APACHE` (Ginux has its own `LICENSE`). The existing text starts with "Copyright (c) 2024-2026 LevitateOS Contributors" (e.g. `tools/recab/LICENSE-MIT:3`).

Without a licence file, the public repos give no rights to anyone. The binaries and package metadata claim MIT OR Apache-2.0. So the claim has no text behind it.

What the images carry today:
- `rec-apps` installs only programs, menu entries, icons and a polkit action (`recipes/rec-apps.rhai:60-75`). It installs no licence text.
- The prebuilt tree comes from `distro/builder/os-recipes/desktop-apps.rhai`. That recipe installs only what the CMake install rules name (`tools/gui/*/CMakeLists.txt`, e.g. `recipe/CMakeLists.txt:50-53`). There is no licence rule.
- The image's `/usr/share/doc/levitate/LICENSES.txt` (`distro/builder/src/source_offer.rs:111-146`) says the project's programs are in the LevitateOS repo. It installs no MIT/Apache text for the project's own programs. That wider gap belongs to REC-19/ACO-02. This note only covers what desktop-apps needs.
- The apps link Qt 6 dynamically (`tools/gui/recipe/CMakeLists.txt:13,47`: `Qt6::Widgets Qt6::Svg`, from the distro's shared Qt, which `desktop-libs` ships). Dynamic linking meets LGPL-3.0's relinking rule: the user can replace the shared library. Still missing: the notice that the programs use Qt under the LGPL. The apps have no About screen that prints copyright notices (no `aboutQt`, no copyright text in `kit/`), so LGPL-3.0 §4(c) is not triggered. §4(a) is still needed: a prominent notice with each copy.
- The recipes catalog reaches the image as a full tree copy. `tools/recipe/src/bin/recipe/runtime.rs:670` (`copy_tree`, skips only `.git`) copies it into `/usr/share/recipe/sources/levitate/`. A licence file added to `recipes/` will therefore reach the image with no code change.

The owner is the only author in all three repos (`git log --format='%an <%ae>'`: one person, three addresses). So the owner can license all past commits now, with no contributor sign-off.

**Trademark (X-10).** `docs/release-readiness.md:212` says: "The names "LevitateOS" and "AcornOS": not checked for conflicts." Nothing else in the repo covers it. There is no brand-use policy. Both names are used as os-release IDs and in the update channel (`levitateos`, `acornos`; `docs/release-engineering.md:239`). A forced rename after more releases would reach every installed system.

## Constraints and prior decisions

- Project convention: MIT OR Apache-2.0, with "LevitateOS Contributors" as the holder, and inbound = outbound (`LICENSE` section 1).
- No source file in the project carries an SPDX header (`git grep -l SPDX-License-Identifier` is empty in the superproject and in tools/recipe). The only SPDX identifiers are two one-line licence files in tools/tui: `kit/core/LICENSE` and `kit/install-state/LICENSE`, each holding just `SPDX-License-Identifier: MIT OR Apache-2.0`.
- CI runs quick checks only. CI states no repo facts of its own; every job is a `cargo xtask` call (`.github/workflows/ci.yml:3-6`). The superproject's `license-check.yml` already checks out all submodules recursively.
- AcornOS is musl: the musl prebuilt archive must carry the same licence files as the glibc one.
- 1.0 is published, so the fix has to reach installed systems.
- Text that users read gives facts and the way forward.

## Options considered

1. **Licence files only, no image change.** This makes the repos clear but leaves the images silent about the Qt notice and the apps' licence. Rejected, because RAB-04 asks for the notice in the images.
2. **Per-file SPDX headers in every `.cpp`/`.h`/`.rhai`/`.ts` (the audit's suggestion).** No other repo in the project uses them, so this would be the only place with headers. It is churn in ~100 C++ files, 120+ recipes and ~235 TUI files, and the licence is the same for every file. A root licence file already covers the whole repo. Rejected as a requirement. Owner decision D3.
3. **A different, no-attribution licence for recipes (0BSD or MIT-0)**, because users and agents copy recipes into their own files. This is defensible, but it breaks the one-licence rule for the project. The gain is small: MIT attribution on a copied script is light. Not recommended. Owner decision D2.
4. **Put the licence folder in recsetup's ab-only and mutable-only trees too** (`distro/contract/src/schema.rs:291-310`), so recab-gui and updater-gui carry their own copy. This duplicates the folder. `rec-apps` is in the desktop default set of both distros and both install kinds (`distro/variants/levitate/distro.toml:212,265`, `distro/variants/acorn/distro.toml:185,245`), so every shipped desktop image carries one folder that covers all four programs. A user can later remove `rec-apps` and keep recab-gui or updater-gui; that is the user's own change after delivery, and Design B step 6 gives those two programs their own one-line notice. Rejected.
5. **Register both marks now.** This costs money before we know whether the names are clear. Do the search first. Owner decision D5.

## Design

### A. Licence files in the three repos

Copy the project's two texts unchanged into the root of each repo:

```
tools/gui/LICENSE-MIT        tools/gui/LICENSE-APACHE
recipes/LICENSE-MIT          recipes/LICENSE-APACHE
tools/tui/LICENSE-MIT        tools/tui/LICENSE-APACHE
```

Copy them byte for byte from `tools/recab/` ("Copyright (c) 2024-2026 LevitateOS Contributors"). In `tools/tui`, delete all five nested licence files: `apps/live-tools/install-docs/LICENSE`, `LICENSE-APACHE` and `LICENSE-MIT`, and `kit/core/LICENSE` and `kit/install-state/LICENSE`. The root files replace them (one copy, nothing old kept). The packages are workspace-only (`kit/core/package.json:4` and `kit/install-state/package.json:4` say `"private": true`; install-docs is reached only through `workspace:*`), so none is published alone and none needs its own file. Their `"license": "(MIT OR Apache-2.0)"` fields stay: they are package metadata that names the root licence.

Add a short "Licence" section to each README:

- desktop-apps: "MIT OR Apache-2.0, at your option. This covers every commit, including those made before this file existed. The programs link Qt 6 (LGPL-3.0-only) dynamically, from the system's own Qt."
- recipes: "The recipe files, pins, generators and index are MIT OR Apache-2.0. The `license` field inside a recipe is the licence of the program it installs, not of the recipe."
- tui-root: the same one-line statement as desktop-apps, without the Qt line.

Commit with sign-off in each submodule. Bump the pointers in the superproject.

### B. Licence notice in the images

0. **Builder source filter.** The builder does not hand all of `tools/gui` to the recipe. `source_files` (`distro/builder/src/desktop_apps.rs:272-316`) keeps every `CMakeLists.txt` and the files under `kit/`, `icons/` and each app's `src/` and `data/`; root files fall through to `_ => false`. `source_snapshot` (`:321-337`) copies exactly that list, and `gui_digest` (`distro/builder/src/prebuilt.rs:1258-1262`) hashes the same copy. So add a match arm that also keeps the three root files `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE`, and add them to the function's doc comment and to the `--input source=` line of the `desktop-apps.rhai` header. This is what puts the licence into the snapshot the compile reads, and into the desktop-apps key. Without it, the install rule in step 1 fails at `cmake --install` because the files are not in `INPUTS.source`.
1. **desktop-apps CMake.** Add one install rule to the top-level `tools/gui/CMakeLists.txt`. It installs `LICENSE-MIT`, `LICENSE-APACHE` and a new `NOTICE` into `${CMAKE_INSTALL_DATADIR}/licenses/desktop-apps/`. The rule sits in the top-level file and not in each app's file, so the folder is installed once for the four apps.
2. **`NOTICE` (new file in tools/gui)**, plain text:
   ```
   recipe-gui, disk-gui, recab-gui and updater-gui: LevitateOS desktop apps.
   Licence: MIT OR Apache-2.0 (LICENSE-MIT, LICENSE-APACHE in this folder).
   Source: https://github.com/LevitateOS/desktop-apps
   These programs use Qt 6 (Qt Widgets, Qt Svg), licensed under LGPL-3.0-only,
   linked dynamically from the system's Qt libraries. You may replace those
   libraries with your own build. Qt's licence text is in /usr/share/licenses;
   /usr/share/doc/levitate/LICENSES.txt says where. Qt source: https://download.qt.io
   ```
   The text names no per-distro path. The two distros lay out `/usr/share/licenses` differently (one folder per package on rpm, one folder per licence identifier on apk; `distro/builder/src/source_offer.rs:111-121`), and `LICENSES.txt` is written on both by the system recipe and already explains its own layout. So NOTICE is the same bytes in both prebuilt archives and cannot go stale when the ACO-02 topic settles the apk layout. No republish is ever needed for a path change.
3. **`desktop-apps.rhai`.** Add the three files to `installed_files()` (`os-recipes/desktop-apps.rhai:69-76`) with mode `0o644`. A build that forgets them then fails in `build()` and `verify()` with "installing wrote no /usr/share/licenses/desktop-apps/NOTICE". No new failure path is needed.
4. **Prebuilt republish.** The source change changes the desktop-apps key. Run `cargo xtask prebuilt publish desktop-apps` for both libc builds. Then move the two pins in `recipes/rec-apps.rhai:47-58` and the date comment at `:14-22`. This is done by hand today, as that comment says.
5. **`rec-apps.rhai`.** Add six FILES rows: three for `glibc/` and three for `musl/`. Each maps `<libc>/usr/share/licenses/desktop-apps/<file>` to `usr/share/licenses/desktop-apps/<file>`, mode `0o644`. Update the `install` step text (`:41`) to mention "and the apps' licence and Qt notice". Bump `PACKAGE.version`.
6. **A notice inside each program (required).** The file in step 2 is owned by `rec-apps`. recab-gui and updater-gui are not: the installer places them from recsetup's A/B-only and mutable-only trees (`distro/contract/src/schema.rs:286-310`, `recipes/rec-apps.rhai:4-10`). A user who removes `rec-apps` keeps those two programs but loses the file. So each program also states the notice itself:
   - recipe-gui and disk-gui: one sentence at the bottom of the shared Help page (`tools/gui/kit/help.cpp`). Only these two apps compile it (`recipe/CMakeLists.txt:29`, `disk/CMakeLists.txt:37`). Text: "These apps are MIT OR Apache-2.0 and use Qt under the LGPL-3.0; see /usr/share/licenses/desktop-apps."
   - recab-gui and updater-gui: they have no Help page, but both build a `QCommandLineParser` with `addHelpOption()` (`recab/src/main.cpp:24`, `updater/src/main.cpp:20`). Add the same sentence to the parser's application description, so `recab-gui --help` and `updater-gui --help` print it.
   This makes the notice visible to people who never look in `/usr/share`, and keeps it with every copy of every program.

The recipes repo needs nothing more for the image. `copy_tree` already copies `LICENSE-*` into `/usr/share/recipe/sources/levitate/`. tools/tui's programs reach the image through the builder. Their licence in the image belongs to the REC-19 topic (project-wide notices for the project's own programs).

### C. A quick check that stops this from coming back

Add a step to `cargo xtask check` (`xtask/src/tasks/check.rs:17`), named "every submodule carries a licence". For each path in `.gitmodules`, it requires either `LICENSE-MIT` and `LICENSE-APACHE`, or a `LICENSE` file (Ginux's form). On failure it prints:

```
tools/gui has no licence file. Copy LICENSE-MIT and LICENSE-APACHE from tools/recab
(the project's licence), or add the repo's own LICENSE if it is a different project.
To skip a repo on purpose, add its path to LICENCE_CHECK_SKIP in xtask/src/tasks/check.rs.
```

The check runs in CI through the existing `cargo xtask check` job. It needs no new workflow and finishes in milliseconds. The override is a skip list kept in xtask code as a constant with a comment, so there is no new config file: `const LICENCE_CHECK_SKIP: &[&str] = &[];`.

### D. Trademark check (X-10)

This is an owner task with a written record. Nothing in the code changes unless the check finds a conflict.

1. **Search** (free public databases), for "LevitateOS", "Levitate", "AcornOS" and "Acorn OS":
   - WIPO Global Brand Database (international registrations, many national offices)
   - EUIPO eSearch and TMview (EU and the national offices, Benelux included)
   - USPTO trademark search
   - Nice classes 9 (software, operating systems) and 42 (software services). Note any live mark in those classes that is identical or close.
   - Common-law use: GitHub, distrowatch.com, crates.io, npm and domain WHOIS for software already sold or distributed under either name.
   - A known risk to check explicitly: "Acorn" is a historic computer brand (Acorn Computers, which made RISC OS). Find out whether any "Acorn" mark for operating systems or computers is still live and who owns it.
2. **Record** the results in a new `docs/trademark-check.md`: date, database, query, class, hits, and the verdict (clear / similar but different field / conflict). Then replace the line at `docs/release-readiness.md:212` with a link to that record.
3. **Brand-use policy**: a short `TRADEMARKS.md` at the superproject root. It says:
   - The code licence does not grant use of the names or logos.
   - Unmodified redistribution may keep the names.
   - A modified system must change `os-release` NAME/ID and the logos.
   - Mentioning the projects by name ("based on LevitateOS") is fine.
   - Questions go to the issue tracker.
   Link it from the website's licences page (`docs/website/src/components/pages/LicensesPage.astro:21`).
4. **If a conflict is found:** write a rename plan as its own design before the next release. It would touch os-release IDs, the update channel `os` field, recipe `systems` values, the website and the repo names. Do it before 1.1 if at all, because each release adds installed systems that carry the old ID.

Use the plain name with no ™/® until a registration exists (® is only legal after registration). Whether to register is D5.

## Changes by component

| Component | Change |
|---|---|
| `tools/gui` (desktop-apps) | add `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`; README "Licence" section; install rule in top-level `CMakeLists.txt`; one sentence in `kit/help.cpp`; the same sentence in the `--help` description of `recab/src/main.cpp` and `updater/src/main.cpp` |
| `recipes` | add `LICENSE-MIT`, `LICENSE-APACHE`; README "Licence" section that separates the recipe licence from the `license` field; `rec-apps.rhai`: six FILES rows, new pins, step text, version; `recipe index` and commit `index.json` (README:48-51) |
| `tools/tui` (tui-root) | add root `LICENSE-MIT`, `LICENSE-APACHE`; remove `apps/live-tools/install-docs/LICENSE{,-APACHE,-MIT}`, `kit/core/LICENSE`, `kit/install-state/LICENSE`; README section |
| `distro/builder/src/desktop_apps.rs` | `source_files` keeps the root `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`; doc comment says so |
| `distro/builder/os-recipes/desktop-apps.rhai` | three entries in `installed_files()`; header's `--input source=` line names the root licence files |
| `xtask/src/tasks/check.rs` | new sweep step "every submodule carries a licence" |
| superproject | submodule pointer bumps; `TRADEMARKS.md`; `docs/trademark-check.md`; `docs/release-readiness.md:212` points to the record |
| `docs/website` | licences page links `TRADEMARKS.md` and lists desktop-apps, recipes and tui-root under the project's licence |
| GitHub | nothing to configure; GitHub detects the licence from the files |

## Installed 1.0 systems

- **The repos:** the licence applies to the source on GitHub the moment it is pushed. Because the README covers all past commits and the owner is the only author, 1.0's apps, built from that same history, are under MIT OR Apache-2.0 too. No action is needed on the machine for the grant to hold.
- **The notice on disk, recipe-gui and disk-gui:** a 1.0 system has no `/usr/share/licenses/desktop-apps`. The new `rec-apps` version reaches it through the next release update. `rec-apps` is `kind: "system"` with no `PACKAGES` (`recipes/rec-apps.rhai:31`), so it is one of the release's group recipes (`distro/builder/src/update_release.rs:75-110`), and `apply-release` installs the release's revision of every group recipe the root holds (`docs/release-engineering.md:115`, and `:160`: "`rec-apps` is a group recipe"): `recupdate apply` on mutable installs, `recab update` on A/B. The same update brings the new Help sentence in recipe-gui and disk-gui, and the recipes catalog copy with its new `LICENSE-*` files, because the base contains `/usr/share/recipe/sources/levitate`.
- **recab-gui and updater-gui on 1.0:** no update delivers them. They live, like recab itself, outside `base.tar.zst`: on the live medium only (`distro/builder/src/pipeline/live_tools.rs:35-47`, recsetup's A/B-only and mutable-only trees), copied into the target once by the install's boot step. `apply-release` replaces only the base and group recipes. So an updated 1.0 machine keeps the 1.0 recab-gui or updater-gui, without the `--help` line, until it is reinstalled from a newer medium, or until the topic that designs how recab and the install tools reach installed systems also carries these two apps. This is not a licence gap on those machines: the `rec-apps` NOTICE file (from the update) covers all four programs while `rec-apps` is installed, which it is by default.
- **Until that update works** (the 1.0→1.1 path is not proven; see the update topic), the mitigation is the website's licences page and the GitHub repos. Both state the licence and the Qt notice. No reinstall is needed for licence reasons. The release notes of the next release say: "The desktop apps now carry their licence and Qt notice in /usr/share/licenses/desktop-apps."
- **Trademark:** nothing changes on installed systems unless the check finds a conflict. If it does, the rename design must say how installed 1.0 systems change their ID or are told to reinstall.

## Verification

- `cargo xtask check` passes with the new step. It fails if one licence file is removed from any submodule: try it locally by renaming one file, then put it back.
- GitHub shows "MIT, Apache-2.0" for desktop-apps, recipes and tui-root (`gh repo view LevitateOS/<repo> --json licenseInfo` is no longer `null`).
- The desktop-apps build: `desktop-apps.rhai`'s `verify()` fails if the licence files are missing, so the prebuilt publish itself proves the files are in both archives. Check them with `tar tzf desktop-apps-{levitate,acorn}.tar.gz | grep licenses/desktop-apps`.
- `recipe info recipes/rec-apps.rhai` compiles the recipe in seconds.
- Fail-before for the source filter: `desktop-apps.rhai`'s `verify()` lists the three files in `installed_files()`. Built with step 0 left out, the publish fails at `cmake --install` (files missing from `INPUTS.source`); built with step 0 and without the CMake rule, it fails in `verify()`. Either way no archive without the licence can be published. No separate test is needed.
- New scenario assertion, part of the next local product run (not CI). In the existing desktop install scenarios in `testing/install-tests`, for both distros and both install kinds, add a check named `licence-notice-desktop-apps`. It checks that `/usr/share/licenses/desktop-apps/{LICENSE-MIT,LICENSE-APACHE,NOTICE}` and `/usr/share/recipe/sources/levitate/LICENSE-MIT` exist on the installed system, and that `recab-gui --help` (A/B) or `updater-gui --help` (mutable) prints "LGPL-3.0". It runs with all other verification once everything is implemented, not between changes.
- Trademark: `docs/trademark-check.md` exists with one row per database and name, and `docs/release-readiness.md:212` points to it.

## Owner decisions

- **D1.** Which licence for desktop-apps and tui-root? **Recommended:** MIT OR Apache-2.0, the same as every other repo.
- **D2.** Which licence for recipes: MIT OR Apache-2.0, or a no-attribution licence (0BSD) so that people and agents can copy recipes freely? **Recommended:** MIT OR Apache-2.0, for one licence everywhere.
- **D3.** Per-file SPDX headers? **Recommended:** no. No source file in the project has one; root files cover every file. Revisit only if outside code with a different licence is ever vendored in.
- **D5.** Register the marks after the search? **Recommended:** no registration for now. Do the search and write the record and the policy before the next release. Register LevitateOS (classes 9 and 42) only if the search is clean and the project starts to get outside users or forks.
- **D6.** If "AcornOS" turns out to be close to a live "Acorn" computing mark: rename AcornOS, or keep it and accept the risk? **Recommended:** decide on the evidence. If a live mark for operating systems exists, rename before 1.1, while the installed base is small.
- **D7.** Should the topic that delivers recab and the install tools to installed systems also deliver recab-gui and updater-gui? **Recommended:** yes. They sit in the same recsetup trees and have the same gap; one design should cover all of them.

## Dependencies and size

- Needs: nothing to start. Part B step 4 needs a desktop-apps prebuilt publish, which runs locally.
- Shares a cause with:
  - the desktop-apps CI topic (RDS-02, REC-10). This note covers the licence half of RDS-02.
  - the licence-and-source-compliance topic (ACO-02, OS-02, REC-19, REC-39). That topic decides how the images carry the project's own MIT/Apache texts and Qt's LGPL text on AcornOS. Part B's NOTICE names no per-distro path, so it does not wait for that outcome.
  - the topic that delivers recab and the install tools to installed systems (D7). recab-gui and updater-gui follow it.
- Reaching installed systems depends on the 1.0→1.1 update topic (release update path).
- Unblocks: plan step 5 in the audit's order ("licence files in desktop-apps and recipes").
- Size: **S** for the licences (six files, three READMEs, one CMake rule, one builder filter arm, two recipe edits, two `--help` lines, one xtask step, one prebuilt publish). **S** for the trademark work (an owner's afternoon of searching plus two short docs). If the check finds a conflict, the rename that follows is **XL** and needs its own design.

## Review response

- (major) Builder's `source_files` filter drops root files, so the top-level install rule would fail and the files would not enter the key: **accepted.** Confirmed at `distro/builder/src/desktop_apps.rs:301-310` (root files hit `_ => false`) and `prebuilt.rs:1258-1262`. Added Design B step 0 (filter arm + doc comment + rhai header), a row in Changes by component, and a fail-before note in Verification.
- (minor) tools/tui has five nested licence files, not two; "no SPDX anywhere" is false: **accepted.** Inventory lists all five; Design A deletes all five and says why the `package.json` `license` fields stay; the SPDX sentence and D3 now say "no source file".
- (minor) NOTICE disappears with `rec-apps` while recab-gui or updater-gui stay: **accepted.** The in-program notice is now required, not D4. The Help page is compiled only into recipe-gui and disk-gui (`recipe/CMakeLists.txt:29`, `disk/CMakeLists.txt:37`), so the reviewer's fix alone would not reach recab-gui or updater-gui; they get the sentence in their `--help` text instead. Option 4 still rejected, with the edge case stated.
- (minor) AcornOS Qt path in NOTICE is a guess baked into a prebuilt: **accepted.** NOTICE now names no per-distro path and points to `/usr/share/doc/levitate/LICENSES.txt`; the ACO-02 dependency no longer blocks the publish.
- (brief fact) recab ships outside `base.tar.zst`: **checked.** recab-gui and updater-gui are in the same place (`live_tools.rs:35-47`, recsetup trees) and no update delivers them; the Installed 1.0 section says so plainly, a reinstall is needed for their new `--help` line, and D7 asks for them to join the recab delivery design. `rec-apps` itself is a group recipe and does reach 1.0 by update.

