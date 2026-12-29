# Our own programs as Recipe packages: the plan of work

Status: **plan, revised 2026-12-29. A1 to A9 and B1 to B11 are written (sections 3 and 4 say what was checked). B12 to B15 are left; the first three wait for the owner.** The design is `own-programs-as-packages.md`;
"section N" below means a section there.

**Everything ships with system release 1.4. Nothing more is published for 1.3** (the owner, 2026-12-29). So nothing is built that only served 1.3 in between, and
there is no old way beside a new one. What makes the crossing from the published 1.3 to 1.4 safe stays whole: section 8, "What 1.4 may not change". A 1.3 computer
installs 1.4 with its own old recupdate, Recipe and recab.

## 1. How to read this

- The steps keep their old names, so other notes still fit: A1 to A9 take recupdate back to system releases, B1 to B15 make our programs packages. A2 is now part
  of B4, and A10 is dropped.
- Each step is one job for one agent. It ends committed and pushed, the submodule first and then its pointer.
- **[OWNER]** marks a step that waits for the owner's word. No other step builds an image, starts a virtual machine or publishes anything.
- "Check" takes seconds to a few minutes: compile, read, and run on files in a temporary folder. The real tests are in section 5, together, at the end.
- **Nothing reaches a computer before B14.**

## 2. Before the start: the owner's answers [OWNER]

**Given on 2026-12-29: yes to all five suggestions of section 12.** The first, our programs as packages in 1.4, is an
item in `docs/requested.toml`. It becomes `in` with the commit of B11, which it names; the build refuses an open one. What still waits:

| Answer | Needed before |
| --- | --- |
| 3. The root key | B12. Only the owner can make it (`docs/release-keys.md`) |

## 3. Part 1: recupdate knows only system releases

**A1 One library for signatures. Written.** Changes: a small crate in Recipe's repository, `tools/recipe/signed/`, because Recipe is also built outside this workspace
and may not depend on a folder beyond its own. Into it go `trust.rs` of recupdate (keys, withdrawn keys, the two overrides, the memory of the last number), the
reading of the signed channel file from `release.rs`, and what both need of `net.rs` and `util.rs`. recupdate uses the crate; its paths, variables and messages stay. Needs: nothing. Done: recupdate has no signature code of its own,
and behaves the same. Check: `cargo check` for both; the existing `channel-trust` program (`testing/install-tests`), which runs recupdate against a local server
with throwaway keys. No machine and no root needed.

**A2 is part of B4.** Recipe never gets the old reader of program updates: B4 writes the new one directly, and B11 would have taken the old one out again.

**A3 recupdate knows only system releases. Written.** `app_updates.rs`, the names, the command and its part of `check.rs` and `notify.rs` are gone. `recupdate
app-updates` answers with an error that names `recipe refresh`. A channel file that still carries program updates is accepted and they are not read, because 1.3's
channel has them. The daily job and the login notice start Recipe's (B4). Needs: A1. Check: compile; `channel-trust`.

**A4 The state table of recupdate. Written.** It comes after A3, when recupdate has one subject left, and before A6 to A8, so each reader is changed once. Changes: `tools/recupdate/docs/states.md`, in the form of
`tools/recab/docs/states.md`: rules, a table, one sentence per state for a person and one for an agent. Two words:
- this computer: settled, installing, cut off in the files, cut off at the boot entry, partly installed, restart due;
- the channel: not checked, not reached, refused, nothing newer, newer.

Three facts from the design bind it. "Partly installed" is read from `unfinished` in Recipe's `release-state`, never from `apps`, which goes in 1.4.
"Installing" is read from the lock, not from the note about an unfinished update. A program that is newer than the release (section 7) is settled, not a fault.
The five faults in `docs/state-machine-audit.md`, section 1 item 3, each get a row that solves them. Nothing is saved, and no state refuses anything new. Needs:
A3. Done: every fault there points to a row. Check: read it against `check.rs`, `apply.rs` and `notify.rs`.

**A5 recupdate says the two words. Written.** Changes: `src/states.rs`, `computer_state` and `channel_state` in `check --json` and in `available.json`, the login
notice from the same words, and `check --offline`: the same answer without the network and without root, for a reader that wants to know how things stand now.
`check --json` prints its report also when the channel was refused or not reached, and still ends with the error. The other fields stay: recab and the apps read them. Needs: A4. Done: a state without a row does not compile. Check: compile; `channel-trust` for the channel's
five words.

**A6 The apps. Written.** Repository `tools/gui`: `kit/release.*` (the two words; the line about `recupdate app-updates` goes), `updater/src/`, `recab/src/window.cpp`,
and in `recipe/src/` a "look for updates" for the system's programs, which asks for the password only when the person presses it (this one part needs B4). Needs: A5. Done: no app names the old command, and the Updater looks again when an update ends outside it. Check: compile the apps
against the local stand-ins.

**A7 recmcp. Written.** `src/tools/system.rs`, `src/ops/system.rs`, `src/events.rs`, the skill `update-the-system`, `web/system/`. It reads the two words;
`recipe.refresh` covers the source `system` (from B4 on). Needs: A5. Done: an agent never hears "nothing newer" for a refused
channel. Check: compile; the conformance tests.

**A8 recweb. Written.** `src/ui/{updater,release,words,server_pages}.rs`. Same content, same check. Needs: A7, because recweb is built on recmcp.

**A9 Texts and test code. Written.** Recipe's manual and `REQUIREMENTS.md`, the READMEs of recupdate and the apps, `AGENTS.md`, `docs/release-engineering.md` (sections
4, 8, 10), `docs/release-runbook.md`, `docs/support-policy.md`, the website; the scenario `app_update.rs` uses the new commands. Needs: A3 and B4. Check: `cargo
xtask check`; `grep` for `app-updates`. What that `grep` still finds is what B11 left in, the tests of it, and 1.3's own release notes.

**A10 is dropped.** Nothing is published for 1.3.

## 4. Part 2: our programs are packages, with 1.4

**B1 The words of the format. Written.** Recipe: `part_of_system` in `ABOUT`; the form of `own-programs.json` and of the signed index (section 5), written in
`docs/recipe-format.md` and `docs/release-engineering.md` section 10, each with one full example. All later steps build on these two files, so they are fixed
first. Needs: the answers. Done: Recipe reads both forms; nothing uses them. Check: compile; `recipe info` on an example.
The list is `src/own_programs.rs`, the index `catalog::programs`. For B6: `recipe_digest` in the list is Recipe's own digest of the recipe
(`Declaration::producer_digest`), not the SHA-256 of the file; with a wrong one the program counts as not yet updated.

**B2 Each program's recipe and its files. Written.** Eight small jobs, one per repository: recab, recupdate, recmcp, recboot, recagent, recguest, `tools/gui` (recab-gui
and updater-gui) and recipe. Each gets its recipe beside the code, and its archive carries all files of section 3.
- recboot: the archive also holds recinit-boot, and the recipe does not name it.
- recguest: its service and device rule are copied from `os-recipes/installed-system.rhai`. B6 takes them out there, so an image made in between still has them.
- recmcp: the Codex settings name the system, so its archive holds them once per system.
- The links that switch a service on: `FILES` keeps a link only inside a whole folder, so the archive has them in folders.
- recagent: sudo's settings are not in it. recupdate: the release keys are not in it.
- recipe: all five Ginux files, without the two images. **The sudo rule names the guard and its protocol only** (`data/sudoers-recipe-ginux`). Recipe goes on
  calling the guard with the folders written out: the short rule allows that too, and on a root of 1.3 the rule demands it. `recipe runtime stage` checks the text of the rule, so that check changes with it.
- OpenRC files are copied into the recipes as they are. Nothing more is done for AcornOS.

Needs: B1. Done: the file list of each recipe equals what the base has today, minus what section 3 leaves in the base. Check: `recipe info`; compare the list
with the published 1.3 base, which can be read on `infra` without changing anything.

**B3 Recipe: the one rule. Written.** `src/system.rs` (`read_receipt`, `write_receipt`, `plan`, `plan_base`), `src/sources.rs`, `release_route.rs`, `system_route.rs`: on
a root with a valid `own-programs.json`, programs show as packages, and those equal to the release go back into the base's entry on writing. Also the menu entry
and icon of the app from 1.3. A root without the file is a 1.3 root, the other one of an A/B pair: its programs are its base, and it takes no update of them. Needs: B1. Done: section 4 holds, including the list that does not fit the record. A
**new** Recipe on 1.3 that applies 1.4 writes the same records as an old one does. Check: with `--root`, on a copy of the 1.3 records and a hand-made list:
`installed`, `remove recab`, and a record that is read, written and unchanged.
Checked on a copy of a published 1.3 record, and on small made-up roots on which the Recipe from before this step and the new one applied the same release: the records
are the same byte for byte. Not tried as root, on a real 1.4 base or on an A/B pair. The rule is in `src/own_programs.rs`.

**B4 Recipe: the signed list as the source `system`. Written.** `recipe refresh` and `recipe refresh system`, as root, fetch it; `recipe --system update NAME` looks for the newest first; Recipe
depends on the crate of A1. The index with its signature, the folder `/var/lib/recipe/signed/`, all checks of section 5's table at
every use, the number across releases, both overrides, "only from the release or the signed list" in the one place where a change is planned. An index that does
not exist yet, or a computer without a channel (a container, Recipe on another system), is "no updates". A new Recipe command shows the notice of waiting program
updates. `recupdate notice` starts `recipe refresh system` after its own look, and `recupdate notify-user` that notice; if either look cannot reach the network, exit
75 stays, so systemd tries again. The messages that name `recupdate app-updates` name `recipe refresh`, and the folder it kept is not read any more. Needs: B1, A1, and B3 (same files). Done: section 5. Check: `channel-trust`, new cases: withdrawn key, lower number, wrong
system, wrong kind of file, past its date, recipe with another checksum.
The rules are in `tools/recipe/src/program_updates.rs`, the commands in `src/bin/recipe/program_route.rs`; the exit codes and JSON are in `release-engineering.md`,
section 10. Checked with `channel-trust trust` on made-up roots, a local server and throwaway keys. Not tried as root, on a real 1.4 base or against the real channel.

**B5 Recipe: safe updates and newer programs. Written.** Three parts: the new program runs once before anything is written (section 6); a newer version stays at a system
release, or all go back when a key no longer counts (section 7); the message about `recab copy` when the other root is older. Needs: B3, B4. Done: section 7's
table. Check: compile; `--root` on a temporary root with a program that exits 1: nothing is written.
Checked in the same program: also a newer version that stays, all that go back when the release dropped the key, and `recab copy` with a stand-in for recab. Also a new Recipe
that updates itself, with a script around the built one. Not tried: a try-out of the programs with a window.

**B6 The builder. Written.** `pipeline/live_tools.rs` (the system half), `base_apps.rs`, `parts.rs`, `os-recipes/install-tools.rhai`, `installed-system.rhai`,
`distro/contract/src/schema.rs`, `container.rs`. It unpacks each program by its recipe, puts the recipes in `system-recipes`, and writes `own-programs.json`. recguest's two files leave the base recipe.
The keys become files of the base itself. LevitateOS's base keeps the four app files, marked as being for 1.3. AcornOCI leaves out our packages by name in place of
their files; recinit-boot and the other files that belong to no package stay in its list. Needs: B2. Done: the base has every file it has today, plus the list. Check: compile; `cargo xtask check`; run the new writer of the list on the
unpacked published 1.3 base and compare paths. **The image itself is untested until B13.** The code is `distro/builder/src/own_programs.rs`; the writer ran for LevitateOS, AcornOS and BLOODLOSS on small stand-in roots with older binaries, not for EmberOS.

**B7 The installer. Written.** `tools/recstrap` (recsetup) installs `recab-gui` on A/B or `updater-gui` on mutable from the release's recipes, like the Recipe app;
`desktop_apps.rs` and `release-medium.rhai` stop copying menu entries. Needs: B2. Done: a mode names one app package. Check: compile; print recsetup's plan for
both modes.

**B8 The publisher. Written.** `xtask/src/tasks/release/`: one way for all programs, which writes `channels/<os>/programs/index.json`, its signature and the recipes.
`publish` puts the first index in the same push as the release. `refresh`, `resign`, `revoke`, `withdraw` and `status` know the second file, which also has an
end date. An update is compared with the package before it: a file beside the keys, a new service or a changed file under `/etc` is refused. So is a recipe of ours that starts a program (new). Another Ginux asks
for the statement of section 5. It replaces the old way in one go. The channel file itself keeps the form 1.3 reads. Needs: B1, and B4 for its check. Done: one way, and 1.3's recupdate accepts the
channel file it writes (`channel-trust compat`). Check:
a dry run of each command into a local folder, read by Recipe of B4.
Checked with throwaway keys on such a folder (`RELEASE_TRY_DIR`), with made-up releases and small stand-in archives: every command, a second release that keeps the list, the
refusals, and updates that Recipe then installed with what they need. The builder made the real archive of recab once in a dry run. recupdate 0.4.0, which 1.3 systems have as
an update, accepts the channel file; 0.3.1 of the 1.3 image was not at hand. Not tried: anything against GitHub or the mirror, `publish` as a whole on a built release, an
update of Firefox to its end, and AcornOS, EmberOS and BLOODLOSS.
`publish` takes the archives from `programs/` in the release folder, where the builder links every file of the system part (`Part::link_outputs`).

**B9 recab. Written.** `src/receipt.rs`: the folder `recipe/signed` beside the old one. Its start-up service stays as it is. Needs: B1. Done: both folders are known as
signed updates. Check: compile.

**B10 Readers, texts and test code. Written.** The apps, recmcp and recweb: a program of ours is an ordinary line in the list, without "Remove"; the state "partly
installed" still fits. The manuals with the lines for repair by hand, `docs/release-engineering.md`, the runbook and `AGENTS.md`. `update.rs`,
`mutable_update.rs`, `app_update.rs` expect packages. Needs: B3 to B9. Check: compile; `cargo xtask check`.
`recipe --system installed --json` says `part_of_system` of each package, and the readers go by it. The Recipe app was tried with its
stand-in in both looks; recmcp's and recweb's pages and the three scenarios were compiled and not run.

**B11 Take the old way out. Written.** Gone from Recipe: `TOOLS`, `APP_UPDATE_NAMES`, `take_tool`, the reader of `/var/lib/recupdate/app-updates/` in
`src/sources.rs`, and `apps` in `release-state`. Gone from the publisher: `tool_update.rs`, Firefox's old pins, and the writing of `apps` and `more`.
Needs: B3 to B10. Done: section 10's table. Check: compile; `channel-trust trust`; every item of the list "What 1.4 may not change" of section 8, read in the code.
A 1.3 computer can hold an update that recupdate kept, with that folder in its records, and the new Recipe is what applies 1.4 there after a cut-off. So these stay, and go in B15:
- Recipe knows the old folder as one of signed updates, and gives what is installed from it back to the first base that has a list
  (`return_updates_of_1_3`, the rest of `return_tools`). Without it the old program would keep its file in 1.4.
- `remove` refuses such a program while the root is still 1.3, because its base no longer has the file.
- The publisher reads `apps` and `more` of the published channel: 1.4 may not bring an older program than they have, and `refresh` keeps them in 1.3's channel.
- recupdate's answer to `app-updates`, and recab's two folders.

**B12 The root key. [OWNER]** The owner makes it; `docs/release-keys.md` has the steps. Then `*.root.pub` and the first signed list of withdrawn keys go into
`distro/keys/release/`. Needs: answer 3. Any time, but before B13.

**B13 Build 1.4. [OWNER]** The image that is built anyway, for LevitateOS and EmberOS, with everything else that waits for it. Never for this work alone. Needs:
all above.

**B14 Tests T2 to T4, then publish 1.4. [OWNER]** Publish LevitateOS first and then EmberOS, with the release, the first index and the channel in one push each.

Ships as: a **system release, reason 2**: it replaces parts of the system (who owns the files, the list, the sudo rule under `/etc`). After it, an update of any
of our programs, Ginux included, is a program update.

A computer that stays on 1.3 works and is offered 1.4, but gets no more program updates. One that takes 1.4 crosses as in section 8. On A/B, 1.3
stays in the other root until `recab copy`.

**B15 Clean up, in the first release after 2027-07-01.** The four app files, the rule for the apps' menu entries, what B11 left in, and the three limits go. It rides along with
that release.

## 5. The real tests: four, in one round

On `infra`, never on the development computer. No image is built for them. A round is one run of one script, and what it finds is fixed together.

| Test | Machine | What only this can show | When |
| --- | --- | --- | --- |
| **T1** | T2's machine, after its `recab copy` | `recipe refresh` finds a signed update on a local channel, and Recipe installs it in the other root; it starts, and the daily job and the notice at login run. A withdrawn key is refused. One recipe that runs inside Ginux | in B14 |
| **T2** | the same machine, a fresh copy | the crossing on A/B: 1.3 takes 1.4, restarts, lists seven packages. An update answers `recab copy`; after it, one program and the Recab app are updated. A folder with a `recab` 99 changes nothing. Then, on the same copy: a broken Recipe is refused, and an update of Recipe with another Ginux is followed by one recipe inside Ginux | in B14 |
| **T3** | a 1.3 with one root | the crossing with the power cut once while the base is written; `recupdate apply` finishes it; Recipe updates itself | in B14 |
| **T4** | a new disk, the 1.4 image | a fresh A/B install lists the packages and the Recab app, and not the Updater | in B14 |

- The cases with a bad signature, a lower number or a date need no machine: `channel-trust` runs them in A1 to A5 and B4.
- T3 needs a second machine, installed once from the published 1.3 image. The installed one is A/B and cannot stand in for it. A mutable computer has no way
  back, so **1.4 is not published before T3 passes.**
- T2 needs one extra Recipe with another Ginux. If 1.4 brings another Ginux than 1.3, a small rebuild of Recipe's archive with 1.3's Ginux is enough.
- EmberOS runs the same code without the apps. Its crossing is not tried by these four. Say so, or let its ordinary release test do it once.

## 6. The order, and what can go side by side

```
A1 → A3 → A4 → A5 → ( A6 | A7 → A8 )                    → A9 → B10
B1 → ( B2, eight jobs → B6 | B7 )
   → ( B3 → B4 → B5 )             → B10 → B11 → B13 [OWNER] → B14 [OWNER] → B15
   → ( B8 ) ( B9 )
B12 [OWNER] at any time before B13
```

- Never side by side: B3, B4, B5 and B11, and the `recipe` job of B2. They change the same files of Recipe.
- B1 and B3 need nothing of Part 1. B4 needs A1.
- A4 is the step to review before going on: three programs build on its words. In Part 2 those are B1 and B3.
