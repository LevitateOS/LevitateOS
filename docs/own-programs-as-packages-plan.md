# Our own programs as Recipe packages: the plan of work

Status: **plan, 2026-12-29. Nothing is built or tested.** The design is `own-programs-as-packages.md`; "section N" below means a section there. Part 1 is its
step 1 (updates for 1.3). Part 2 is its step 2 (system release 1.4).

**Changed on 2026-12-29: nothing more goes to 1.3** (the owner: "don't fix things for 1.3 anymore"). So A10 is dropped, and all of Part 1 reaches computers with
1.4. What exists only to serve 1.3 with program updates in between is not built: above all the move of the old reader in A2, which B11 would take out again.
What makes the crossing from 1.3 to 1.4 safe stays as it is. Where the text below says otherwise, this counts.

## 1. How to read this

- Steps of Part 1 are A1 to A10, those of Part 2 B1 to B15. "1.3" and "1.4" always mean releases.
- Each step is one job for one agent. It ends committed and pushed, the submodule first and then its pointer.
- **[OWNER]** marks a step that waits for the owner's word. No other step builds an image, starts a virtual machine or publishes anything.
- "Check" takes seconds to a few minutes: compile, read, and run on files in a temporary folder. The real tests are in section 5, together, at the end of each
  part.
- **Nothing reaches a computer before A10 and B14.** So after every other step a computer in the field is exactly as it was. A1 to A9 ship with A10 as program
  updates, B1 to B11 with system release 1.4.

**One rule for the whole of Part 2: add first, remove last.** Between the first commit of Part 2 and the day 1.4 is out, 1.3 may need an urgent fix. There is
one branch. So the new way counts only on a root that has `own-programs.json`, and the old way keeps working beside it, in Recipe and in the publisher, until
step B11 takes it out. Until then every commit of Recipe can still go to 1.3 as an update.

## 2. Before the start: the owner's answers [OWNER]

**Given on 2026-12-29: yes to all five suggestions.** So A1 can start; A4 and A5 are in; B8 and B11 are done as written.

The five questions in section 12. What waits for which:

| Answer | Needed before |
| --- | --- |
| 1. Part 1 now, Part 2 in 1.4 | A1. After a yes to Part 2, it goes into `docs/requested.toml` as `open`, so that no 1.4 is built without it. It becomes `in` after B11, because the build refuses an open request |
| 2. No program updates for 1.3 once 1.4 is out | B8 and B11. A no means: B11 is not done, and B8 keeps both ways |
| 3. The root key | B12. Only the owner can make it (`docs/release-keys.md`) |
| 4. recupdate's states | A4. A no means: A4 and A5 are left out, and A6 to A8 only change the command and where program updates are read |
| 5. The compiler image stays in the system | B2 and B6 |

## 3. Part 1: Recipe alone deals with program updates, on 1.3

**A1 One library for signatures.** Changes: a small crate in Recipe's repository, `tools/recipe/signed/`, because Recipe is also built outside this workspace
and may not depend on a folder beyond its own. Into it go `trust.rs` of recupdate (keys, withdrawn keys, the two overrides, the memory of the last number), the
reading of the signed channel file from `release.rs`, and what both need of `net.rs` and `util.rs`. recupdate uses the crate; its paths, variables and messages stay. Needs: nothing. Done: recupdate has no signature code of its own,
and behaves the same. Check: `cargo check` for both; the existing `channel-trust` program (`testing/install-tests`), which runs recupdate against a local server
with throwaway keys. No machine and no root needed.

**A2 Recipe fetches, checks and keeps program updates.** Changes: `app_updates.rs` of recupdate moves to `tools/recipe/src/`, with the same rules, folder and
form (`/var/lib/recupdate/app-updates/SERIAL/`). `recipe refresh` and `recipe refresh system`, as root, read the channel. `recipe --system update NAME` looks
for the newest first. A new `recipe` notice command shows what waits. Files: `src/sources.rs`, `src/bin/recipe/{cli,commands,system_route}.rs`. The messages
that name `recupdate app-updates` name `recipe refresh`. Recipe's version goes up. Needs: A1. Two things to watch. The old recupdate may write the same folder
at the same time, so writing keeps today's way: the same lock, a new folder, then one swap. What a key withdrawn since signed is still dropped first,
also without a network. And 0 programs waiting must stay a normal answer on a computer that has no channel
(a container, or Recipe on another system). Done: with only this new Recipe, `refresh`, `updates` and `update` work without recupdate. Check: compile;
`channel-trust` cases for program updates pointed at `recipe refresh` (written here, with the code).

**A3 recupdate knows only system releases.** Changes: `app_updates.rs`, the names, the command and its part of `check.rs` and `notify.rs` go. `recupdate
app-updates` answers with an error that names `recipe refresh`. After its own look, `recupdate notice` starts `recipe refresh system`, and `recupdate notify-user`
starts Recipe's notice. If one of the two looks cannot reach the network, exit 75 stays, so systemd tries again. `UPDATE-NEEDS`: the Recipe of A2. Version up.
Needs: A2. Done: recupdate has no list of programs any more. Check: compile; the rest of `channel-trust`; `grep` for `app_updates`, `firefox` and `web-console`.

**A4 The state table of recupdate.** A4 and A5 are not part of the design; they wait for answer 4. This is their right place. After A3 recupdate has one subject left, so the table does not have to describe program updates
that go away. And it comes before A6 to A8, so each reader is changed once. Changes: `tools/recupdate/docs/states.md`, in the form of
`tools/recab/docs/states.md`: rules, a table, one sentence per state for a person and one for an agent. Two words:
- this computer: settled, installing, cut off in the files, cut off at the boot entry, partly installed, restart due;
- the channel: not checked, not reached, refused, nothing newer, newer.

Three facts from the design bind it. "Partly installed" is read from `unfinished` in Recipe's `release-state`, never from `apps`, which goes in 1.4.
"Installing" is read from the lock, not from the note about an unfinished update. A program that is newer than the release (section 7) is settled, not a fault.
The five faults in `docs/state-machine-audit.md`, section 1 item 3, each get a row that solves them. Nothing is saved, and no state refuses anything new. Needs:
A3. Done: every fault there points to a row. Check: read it against `check.rs`, `apply.rs` and `notify.rs`.

**A5 recupdate says the two words.** Changes: `src/states.rs`, two fields in `check --json` and in `available.json`, the login notice from the same words. The
old fields stay, because an older app reads them. Needs: A4. Done: a state without a row does not compile. Check: compile; `channel-trust` for the channel's
five words.

**A6 The apps.** Repository `tools/gui`: `kit/release.*` (the two words; the line about `recupdate app-updates` goes), `updater/src/`, `recab/src/window.cpp`,
and in `recipe/src/` a "look for updates" for the system's programs, which asks for the password only when the person presses it. Each app's `UPDATE-NEEDS`:
recipe and recupdate. Needs: A2, A5. Done: no app names the old command, and the Updater looks again when an update ends outside it. Check: compile the apps
against the local stand-ins.

**A7 recmcp.** `src/tools/system.rs`, `src/ops/system.rs`, `src/events.rs`, the skill `update-the-system`, `web/system/`. It reads the two words;
`recipe.refresh` covers the source `system`. `UPDATE-NEEDS`: recipe and recupdate. Needs: A2, A5. Done: an agent never hears "nothing newer" for a refused
channel. Check: compile; the conformance tests.

**A8 recweb.** `src/ui/{updater,release,words,server_pages}.rs`. Same content, same check. Needs: A7, because recweb is built on recmcp.

**A9 Texts and test code.** Recipe's manual and `REQUIREMENTS.md`, the READMEs of recupdate and the apps, `AGENTS.md`, `docs/release-engineering.md` (sections
4, 8, 10), `docs/release-runbook.md`, `docs/support-policy.md`, the website; the scenario `app_update.rs` uses the new commands. Needs: A2 and A3. Check: `cargo
xtask check`; `grep` for `app-updates`.

**A10 Build, test, publish. [OWNER]**
1. Build the prebuilts of the changed tools and the apps. No image, no kernel. EmberOS uses the same tools and has no apps.
2. Test T1 (section 5) with exactly those programs.
3. Publish, for LevitateOS and for EmberOS: `recipe`, then `recupdate`, then `recmcp`; then, in any order, `web-console` on EmberOS, and `rec-apps`,
   `recab-gui`, `updater-gui` on LevitateOS. Read each dry run first; the runbook names what to leave out.

Ships as: updates of these programs. None of the three reasons for a system release applies: no file under `/etc` and no new service changes. If a dry run says
otherwise, the change is left out of the update or the step goes back.

If we stop after `recipe`, a computer works, and both programs can fetch program updates into the same folder. If we stop after `recupdate`, it works too: that
update brings the new Recipe, and where an older app names the old command, its error names the new one.

A computer that takes nothing stays as it is and still finds system releases. **Part 1 can be the end:** the lists stay, and a Ginux fix still waits for a
system release.

## 4. Part 2: our programs are packages, with 1.4

**B1 The words of the format.** Recipe: `part_of_system` in `ABOUT`; the form of `own-programs.json` and of the signed index (section 5), written in
`docs/recipe-format.md` and `docs/release-engineering.md` section 10, each with one full example. All later steps build on these two files, so they are fixed
first. Needs: the answers. Done: Recipe reads both forms; nothing uses them. Check: compile; `recipe info` on an example.

**B2 Each program's recipe and its files.** Eight small jobs, one per repository: recab, recupdate, recmcp, recboot, recagent, recguest, `tools/gui` (recab-gui
and updater-gui) and recipe. Each gets its recipe beside the code, and its archive carries all files of section 3. The names of the programs inside the archives
stay, because the publisher still uses them for 1.3.
- recboot: the archive also holds recinit-boot, and the recipe does not name it.
- recguest: its service and device rule are copied from `os-recipes/installed-system.rhai`. B6 takes them out there, so an image made in between still has them.
- recmcp: the Codex settings name the system, so its archive holds them once per system.
- The links that switch a service on: `FILES` keeps a link only inside a whole folder, so the archive has them in folders.
- recagent: sudo's settings are not in it. recupdate: the release keys are not in it.
- recipe: all five Ginux files, without the two images. **The sudo rule names the guard and its protocol only** (`data/sudoers-recipe-ginux`). Recipe goes on
  calling the guard with the folders written out: the short rule allows that too, and the rule on 1.3 demands it. `recipe runtime stage` checks the text of the rule, so that check changes with it. An
  urgent update for 1.3 leaves the rule out (`--leave-out`), as the runbook does today.
- OpenRC files are copied into the recipes as they are. Nothing more is done for AcornOS.

Needs: B1. Done: the file list of each recipe equals what the base has today, minus what section 3 leaves in the base. Check: `recipe info`; compare the list
with the published 1.3 base, which can be read on `infra` without changing anything.

**B3 Recipe: the one rule.** `src/system.rs` (`read_receipt`, `write_receipt`, `plan`, `plan_base`), `src/sources.rs`, `release_route.rs`, `system_route.rs`: on
a root with a valid `own-programs.json`, programs show as packages, and those equal to the release go back into the base's entry on writing. Also the menu entry
and icon of the app from 1.3. Without the file: exactly today's behaviour. Needs: B1. Done: section 4 holds, including the list that does not fit the record. A
**new** Recipe on 1.3 that applies 1.4 writes the same records as an old one does. Check: with `--root`, on a copy of the 1.3 records and a hand-made list:
`installed`, `remove recab`, and a record that is read, written and unchanged.

**B4 Recipe: the signed list as the source `system`.** The index with its signature, the folder `/var/lib/recipe/signed/`, all checks of section 5's table at
every use, the number across releases, both overrides, "only from the release or the signed list" in the one place where a change is planned. An index that does
not exist yet is "no updates". Needs: B1, A1, and B3 (same files). Done: section 5. Check: `channel-trust`, new cases: withdrawn key, lower number, wrong
system, wrong kind of file, past its date, recipe with another checksum.

**B5 Recipe: safe updates and newer programs.** Three parts: the new program runs once before anything is written (section 6); a newer version stays at a system
release, or all go back when a key no longer counts (section 7); the message about `recab copy` when the other root is older. Needs: B3, B4. Done: section 7's
table. Check: compile; `--root` on a temporary root with a program that exits 1: nothing is written.

**B6 The builder.** `pipeline/live_tools.rs` (the system half), `base_apps.rs`, `parts.rs`, `os-recipes/install-tools.rhai`, `installed-system.rhai`,
`distro/contract/src/schema.rs`, `container.rs`. It unpacks each program by its recipe, puts the recipes in `system-recipes`, and writes `own-programs.json`. recguest's two files leave the base recipe.
The keys become files of the base itself. LevitateOS's base keeps the four app files, marked as being for 1.3. AcornOCI leaves out our packages by name in place of
their files; recinit-boot and the other files that belong to no package stay in its list. Needs: B2. Done: the base has every file it has today, plus the list. Check: compile; `cargo xtask check`; run the new writer of the list on the
unpacked published 1.3 base and compare paths. **The image itself is untested until B13.**

**B7 The installer.** `tools/recstrap` (recsetup) installs `recab-gui` on A/B or `updater-gui` on mutable from the release's recipes, like the Recipe app;
`desktop_apps.rs` and `release-medium.rhai` stop copying menu entries. Needs: B2. Done: a mode names one app package. Check: compile; print recsetup's plan for
both modes.

**B8 The publisher.** `xtask/src/tasks/release/`: one way for all programs, which writes `channels/<os>/programs/index.json`, its signature and the recipes.
`publish` puts the first index in the same push as the release. `refresh`, `resign`, `revoke`, `withdraw` and `status` know the second file, which also has an
end date. An update is compared with the package before it: a file beside the keys, a new service or a changed file under `/etc` is refused. So is a recipe of ours that starts a program (new). Another Ginux asks
for the statement of section 5. The old way stays for 1.3's channel. Needs: B1, and B4 for its check. Done: a dry run for 1.3 prints what it does today. Check:
a dry run of each command into a local folder, read by Recipe of B4.

**B9 recab.** `src/receipt.rs`: the folder `recipe/signed` beside the old one. Its start-up service stays as it is. Needs: B1. Done: both folders are known as
signed updates. Check: compile.

**B10 Readers, texts and test code.** The apps, recmcp and recweb: a program of ours is an ordinary line in the list, without "Remove"; the state "partly
installed" still fits. The manuals with the lines for repair by hand, `docs/release-engineering.md`, the runbook and `AGENTS.md`. `update.rs`,
`mutable_update.rs`, `app_update.rs` expect packages. Needs: B3 to B9. Check: compile; `cargo xtask check`.

**B11 Take the old way out.** As late as possible: when 1.4 is about to be built. Recipe: `TOOLS`, `APP_UPDATE_NAMES`, `take_tool`, `return_tools`, the reader
of A2 and its folder. Publisher: `tool_update.rs`'s list, `apps` and `more`. Kept until 2027-07-01: everything under "What 1.4 may not change" in section 8.
Needs: B3 to B10, answer 2. Done: section 10's table. Check: compile; `grep` for the names; every item of that list of section 8, read in the code. From here on
Recipe's newest source is for 1.4 only. If 1.3 needs an urgent fix before 1.4 is out, this step is reverted, the fix goes out, and the step is done again. There is one branch, so there
is no older line to fix it on.

**B12 The root key. [OWNER]** The owner makes it; `docs/release-keys.md` has the steps. Then `*.root.pub` and the first signed list of withdrawn keys go into
`distro/keys/release/`. Needs: answer 3. Any time, but before B13.

**B13 Build 1.4. [OWNER]** The image that is built anyway, for LevitateOS and EmberOS, with everything else that waits for it. Never for this work alone. Needs:
all above.

**B14 Tests T2 to T4, then publish 1.4. [OWNER]** Publish LevitateOS first and then EmberOS, with the release, the first index and the channel in one push each.

Ships as: a **system release, reason 2**: it replaces parts of the system (who owns the files, the list, the sudo rule under `/etc`). After it, an update of any
of our programs, Ginux included, is a program update.

A computer that stays on 1.3 works and is offered 1.4, but gets no more program updates (answer 2). One that takes 1.4 crosses as in section 8. On A/B, 1.3
stays in the other root until `recab copy`.

**B15 Clean up, in the first release after 2027-07-01.** The four app files, the rule for the apps' menu entries, and the three limits go. It rides along with
that release.

## 5. The real tests: four, in two rounds

On `infra`, never on the development computer. No image is built for them. A round is one run of one script, and what it finds is fixed together.

| Test | Machine | What only this can show | When |
| --- | --- | --- | --- |
| **T1** | the installed 1.3 (A/B), a fresh copy | `recipe refresh` finds a signed update on a local channel, and Recipe installs it in the other root; it starts, and the daily job and the notice at login run. A withdrawn key is refused. One recipe that runs inside Ginux | in A10 |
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
Part 1:  A1 → A2 → A3 → A4 → A5 → ( A6 | A7 → A8 | A9 ) → A10 [OWNER]
Part 2:  B1 → ( B2, eight jobs → B6 | B7 )
             → ( B3 → B4 → B5 )           → B10 → B11 → B13 [OWNER] → B14 [OWNER] → B15
             → ( B8 ) ( B9 )
         B12 [OWNER] at any time before B13
```

- Never side by side: A2, B3, B4, B5 and B11, and the `recipe` job of B2. They change the same files of Recipe.
- B1 can start while Part 1 waits for its build. B3 starts after A2 is pushed. Part 2 does not need Part 1 on the computers.
- A4 is the step to review before going on: three programs build on its words. In Part 2 those are B1 and B3.
