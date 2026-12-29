# Our own programs as Recipe packages

Status: **design, 2026-12-29. The owner said yes to all five suggestions of section 12 the same day. Later that day: nothing more is published for 1.3, so both steps ship with 1.4.** What is written is in the plan, `own-programs-as-packages-plan.md`. It rests on reading today's code and that of the published 1.3.
"1.4" below means the first system release made this way.

## 1. In short

1. **Recipe alone deals with program updates.** It finds them, checks the signature, tells you and installs them, its own
   and recupdate's too. recupdate only knows whole system releases.
2. **Each program of ours is an ordinary Recipe package from the first install.** Its own recipe says which files it has and
   that it is part of the system. The hard-coded lists go.
3. **Ginux travels inside Recipe's package.** One update brings both, so those two always fit each other. A fix in Ginux no
   longer needs a system release.
4. **They stay provably ours.** They come from the release or from a list signed with our release key, never from anywhere
   else. Withdrawn keys count, once a root key exists (decision 3).
5. **A 1.3 computer gets across with its ordinary system update to 1.4.** The release file still holds every program, as
   today, plus one small list of which file belongs to which program. 1.3 does not know the list and writes everything as
   system files. 1.4's Recipe reads the list and sees packages.

It comes in two steps:

| Step | Brings | Reaches computers as |
| --- | --- | --- |
| 1 | Point 1: the overlap between Recipe and recupdate is gone | with system release 1.4, like step 2 |
| 2 | Points 2 to 5 | system release 1.4. The reason it needs one: it replaces parts of the system |

Step 2 does not need step 1 on the computer. A plain 1.3 crosses safely. Two points of the direction are changed:

| Direction | Changed to | Why |
| --- | --- | --- |
| Ginux **and Recipe's runtime** are packages | Ginux yes. The compiler image stays in the system | It is 1.29 GB and did not change in any published release. The approved smaller system update counts on it being a system file |
| The two apps are like the other programs | They are installed like the Recipe app: Recab on A/B, Updater on mutable | Today every LevitateOS has both programs, and one of them is of no use. EmberOS has no desktop and has neither |

## 2. The three choices

- **(a) The direction: every program a package.** Takes away both the overlap and the lists. The work is in Recipe,
  recupdate, the builder, the publisher, the installer and the apps.
- **(b) The smallest change:** the lists become one file, and Recipe calls `recupdate app-updates` by itself. Roughly half
  the work. But recupdate still does the program work, only hidden, and Ginux stays stuck.
- **(c) Leave it.** Every new program is entered by hand in three lists and in the builder. A Ginux fix keeps waiting for a
  system release. The overlap you dislike stays.

**Chosen: (a).** Most of it exists: the Recipe app, the firewall and the login screen are already packages installed this
way, and the publisher already writes a recipe for every program update.

## 3. What is a package, and what stays

There are two kinds. **Part of the system** means: in every image, in every release file, cannot be removed. **Default
program** means: put in by the installer, can be removed, as the Recipe app is today.

| Program | Kind | Files its package owns |
| --- | --- | --- |
| recipe | part of the system | `recipe`, its guard, its manual pages, all five Ginux files with Ginux's licences, the sudo rule, the shell and session settings |
| recab | part of the system | `/usr/bin/recab` |
| recupdate | part of the system | the program, the daily check, the check after an update, the notice at login |
| recmcp | part of the system | the program, its two user services, the Codex settings |
| recboot | part of the system | the program and its refresh service |
| recagent | part of the system | its four programs, sockets, services, polkit action, notices |
| recguest | part of the system | the program, its service and its device rule. The base recipe writes the last two today |
| recab-gui | default program, A/B only | program, polkit action, menu entry, icon |
| updater-gui | default program, mutable only | the same |
| firewall, login-screen, rec-apps, web-console, Firefox | as today | as today |

The links that switch a service on, and a program's own licences, belong to the package too.

**What stays in the system base, and why**

| Part | Why |
| --- | --- |
| recinit-boot | It starts the computer. It is built in one archive with recboot; the base takes the one file, the package the other |
| The release keys and the list of withdrawn keys | They decide what is ours. They become files of the base itself, so no update can change them. The publisher refuses an update that adds a file beside them |
| The compiler image, the minimal image, their references and the list of allowed images | They form one set. See section 1 |
| sudo's settings that name recagent, and the accounts | They belong to sudo and to the system. recagent cannot be removed, so they always find it |
| The shipped copy of the recipe catalog, and the folders Recipe works in | They are content and places of the system, not the program |
| recab's start-up service | It may exist on A/B only, so recab goes on writing it itself, as today. This is the one file of a program that its package does not own |

## 4. The recipe of a program

It lives in the program's own repository, beside the code. It uses the format of today: `PACKAGE`, `SOURCES` and `FILES`.
`FILES` is already a plain list that can be read without running anything. One word is new: `part_of_system: true` in
`ABOUT`.

The builder reads it. For each such program it unpacks the archive by the recipe's `FILES`, puts the recipe with the
release's other recipes (`/usr/lib/recipe/system-recipes`), and enters the program in one generated file,
`/usr/lib/recipe/own-programs.json`: name, version, recipe and files. That file replaces the lists in the code.

**On a computer only `own-programs.json` counts**, never what a recipe says about itself. It is a file of the base, so no
package can change it. For a name in it, four things hold:

1. `recipe --system remove recab` is refused, as today for an updated tool.
2. A system release always installs it, also when it is new in that release.
3. The new version must run once before it is put in place (section 6).
4. It is taken only from the release or from the signed list, never from another source, a folder or a file. That holds for
   install, update and dependencies, because it is checked in the one place where a change is planned. It is today's refusal
   kept: now the base owns those files, and any other recipe meets them there.

The builder and the publisher fill in the version, the address and the checksum. A need for a newer version of another
program stays in `UPDATE-NEEDS` and becomes a dependency: Recipe installs both in one change, or neither.

**One rule makes them packages.** Recipe reads a root's records in one place. There, a program in the list that has no
package of its own yet is shown as that package, with its files taken out of the base. When Recipe writes the records, a
program that is still exactly the release's goes back into the base's entry. The same rule splits the release file. It
serves a fresh install, a new release and a computer that came from 1.3 alike, so there is nothing to convert.

On disk the records therefore keep today's form: a base, plus a package for each program that was updated by itself. recab
reads that form already and needs no copy of the rule.

The list counts only when the base's record names `own-programs.json` with exactly the checksum the file has. If a power cut
leaves the new list beside the old record, the root is read as before until the change is finished.

## 5. Where program updates come from

### Step 1

recupdate no longer deals with programs at all: it finds, checks and installs system releases. Its reader of program updates
is not moved to Recipe, because step 2 replaces it and both ship together.

The code that checks signatures, keys and withdrawn keys becomes one small library that both programs use, as recab and
recupdate already share recboot's code. The keys and the memory of withdrawn keys exist once, in their present place.

### Step 2, with 1.4

**The signed list is an ordinary recipe index with a signature.** Recipe can already fetch an index, keep it, compare
versions with it, and download a recipe that must have the checksum the index names. The publisher writes one for each
system, `channels/<os>/programs/index.json`, signed with the release key, with the recipes beside it. It belongs to the
source `system`, which is built into Recipe and today holds the release's recipes. So the app, recmcp, `refresh` and
`updates` need no second path.

An entry adds to an ordinary one: the date, the notes and the oldest release it works on. The file adds: that it is a list
of programs (so no other signed file can pass for it), the system, a number, the newest release, and its dates. A release
does not empty it; an entry stays until a newer one replaces it. It is a file of its own because 1.3 refuses a channel file
above 64 KiB, system releases included, and a full list is about 59 KiB.

### How a computer knows it is ours

| Check | If not |
| --- | --- |
| The signature fits a key in the base | refused |
| That key is not withdrawn | refused |
| The list is for this system and no older release than the installed one, and its number is not lower than one seen before | refused |
| The online list of withdrawn keys was read in the same run | the new list is not kept; the one before stays |
| The recipe and the archive have the SHA-256 the signed list and the signed recipe name | refused |
| The list is not past its date | **a warning only**; it stays usable |

These are today's checks. The two overrides move along with the same meaning: `--skip-revocation-check` and
`--trust-revoked-key`. As today, the number is forgotten when the key that signed it is withdrawn; otherwise a thief could
block every later list with one high number. New is that it no longer starts again at each release.

**The root that is written decides.** Its keys and withdrawn keys count, together with the withdrawn keys this computer
remembers. At a system release those are the new base's. So a key that a release drops is worth nothing in that release.

**The proof is kept.** The signed list and the recipe of each installed update stay in `/var/lib/recipe/signed/` for as long
as a root has that version. The record already names the recipe's path, so its format does not change. At every later use
the signature and the withdrawn keys are checked again. So a key withdrawn yesterday stops an update downloaded last week.

**No list of allowed names.** What the signed list names may be updated, if the computer has it. The lists in the code add
no safety: who holds the key can publish a whole system release.

**The publisher's rule for a system release stays** (`release-engineering.md`, "When a change needs a system release"). One
case changes: "another Ginux" no longer refuses an update of Recipe. Instead the publisher asks for a statement that a
recipe was run on an installed system with the new Ginux and the compiler image of the oldest release the update is for.
That image stays behind when Ginux moves, so this pair must be tried.

### Who does what

- **Recipe** finds, checks, shows and installs every program update, and says so when there is one.
- **recupdate** finds, checks and fetches system releases, installs them on a mutable system, runs the check after an
  update, and knows the support dates. Nothing about single programs.
- **recab** does what it does now. With 1.4 it learns the name of the new folder of signed recipes.

**One daily job, one switch.** recupdate's daily check stays. When it has looked for a release it starts `recipe refresh
system`, and its notice at login starts Recipe's. `check = off` in `/etc/recupdate.conf` stops both, as now. Recipe has no
timer of its own and never reads recupdate's settings.

## 6. How Recipe updates itself and Ginux

**Why it can work at all.** Installing our programs only downloads, checks and copies. It starts nothing inside Ginux. So
Recipe can be repaired while Ginux is broken. Today that holds because the publisher writes these recipes itself. From 1.4 on
they are our own files, so the publisher refuses one that starts a program. Each file is replaced in one step: at any moment it
is the whole old one or the whole new one.

**Before anything is written**, Recipe starts the new program once from where it was unpacked. `recipe` must read the
records of the root it is for and answer; the others must answer `--version`. If that fails, nothing is changed and the
message says so. This is the only new check, and it follows from the rule that a computer is never left without a working
Recipe or recab. 1.3 does not have it, so the crossing itself runs without it.

**When the power fails halfway**, the next change finishes or undoes it from the journal, as today.

**When the new one starts but does not work well**

| | A/B system | Mutable system |
| --- | --- | --- |
| Where the update goes | the other root, by the running Recipe and recab. It counts after a restart | the running system, at once |
| New recab is broken | The new root is not made the default. The next start is the old root again, by itself | recab has no work here |
| New Recipe is broken | Start the other root. It has the old Recipe, which can write the broken root again | If it can still install, the fix comes as an update. If not: by hand, see below |
| New Ginux is broken | The same. Until then Recipe can still update itself | Recipe can still update itself |

**By hand, on a mutable system:** the signed list names the archive and its SHA-256. Download it, check it, and put the one
file `/usr/bin/recipe` in place. It needs nothing beside it. The manual gets these lines. This is for one small case: a
signed Recipe that starts and reads the records, but cannot install. A second copy of Recipe on every computer for that
would break your rule that only the installed version stays on the disk.

**What both roots share.** Ginux keeps its working files in `/var/lib/recipe/ginux`, and both roots use that folder. A Ginux
that writes these files differently needs another folder. Today the sudo rule under `/etc` spells out the folder, and only a
system release may change that file. So 1.4's rule names the guard and its protocol only. The guard belongs to root, travels
with Recipe, and already refuses every folder but its own.

## 7. A new system release and programs that are already newer

Today a release takes every program back into the base in the release's version, also when yours was newer. The newer one is
then offered a second time. New rule: **the newer version stays, as long as the key that signed it still counts in the new
release.**

That is safe because of what the publisher already enforces: a release never brings an older program than an update did. So
a program can only be newer than the release if we published it after that release, and for it.

| The computer has | Result |
| --- | --- |
| an older or the same version | the release's version, from the release file, no download |
| a newer version | yours stays |
| a newer version whose key was dropped or withdrawn | all our updated programs go to the release's versions, in the same change |
| not yet a program that is new in the release and part of the system | it is installed |
| a default program you removed | it stays away |
| a program that is part of the system and that we dropped | it is removed with the old base, as today |

In the third row all of them go, not one: the release's own set always fits together, so nobody has to work out which
program needs which version of another. The rule covers our own programs. Firefox and the firewall bring packages of the
distribution, which must fit the release. They take the release's version, as today, and a newer one is offered again.

## 8. How a published 1.3 gets across

1.3's Recipe deletes what the new base does not have, and then installs only packages the computer already lists. A 1.4
without our programs in its release file would leave a system without Recipe and recab. So **the release file always holds
the programs.**

### What 1.3 does with 1.4, step by step

1. 1.3's recupdate reads the channel file. It sees a newer release, checks it and downloads it, as for any release. The
   channel has no program updates any more, which it accepts.
2. On A/B, `recab update` first makes the other root a copy of the running one. On a mutable system `recupdate apply` works
   on the running system.
3. The Recipe of the **running** system applies the release, whichever version of it was installed.
   - Programs that were updated by themselves go back to the base.
   - The new base replaces the old one in one journaled change. All our programs are in it, so all are written, in 1.4's
     version, as system files. `own-programs.json` is written too, as an ordinary file.
   - The default programs the computer has are updated from 1.4's recipes, as at each release.
4. On A/B, recab asks the **new** recab to write its start-up service, and writes the boot entry. You restart.
5. 1.4's Recipe reads the records by the rule of section 4 and shows the programs as packages. From then on the computer
   behaves as a fresh install does.

**The two apps.** 1.3 computers have the Recab and Updater programs as system files, and the menu entry and icon of the one
that fits, which no package owns. LevitateOS's release file carries the two programs and their two polkit actions for 1.3
alone, and the list marks them so. 1.4's Recipe makes a package of the app whose menu entry is there. It takes the menu
entry and icon as they are on the disk, as it does today, so its next update can replace them. It leaves the other app
alone, and the next release removes it. EmberOS never had these files.

### The first program update after crossing, on A/B

Program updates go into the other root, and that one is still 1.3. A signed update is judged by the release of the root it
goes into, as today, and nothing in the new list is for a release before 1.4. So Recipe says what to do: `recab copy`, then
the update (section 9). Recipe does not make that copy itself. The same happens after any later release when an update needs
the new one.

This also keeps 1.3's recab safe, which would fail on a root that records a program from the new folder: only a root of 1.4
or later ever gets such a record, and only from a running 1.4.

### What happens when a computer does something else

| Situation | What happens |
| --- | --- |
| Plain 1.3, never took a program update | The way above. This is the normal case |
| 1.3 with some or all programs updated, step 1 included | The same. 1.3 gives them back to the base first |
| 1.3 with a program newer than in 1.4 | It gets 1.4's version. 1.4 then offers the newer one |
| Skips 1.4 and goes to 1.5 | The same way, until the date below |
| A/B, stops while writing | Only the other root is unfinished. It cannot be started, and the running 1.3 is untouched. `recab update` again finishes it |
| A/B, 1.4 does not start | The computer starts 1.3 again by itself |
| A/B, goes back to 1.3 after using 1.4 | 1.3 has its own old programs and its own records. It never reads the new list or Recipe's new folder |
| ... and then runs `recab copy` there | The 1.4 root is overwritten with 1.3, as after any release. 1.4 has to be installed again |
| Mutable, power fails during or after the base | The next `recupdate apply` finishes it. Recipe is at each moment the whole old or the whole new file |

A mutable computer has no other root to fall back on at the crossing. That is why check 3 in section 11 must pass before 1.4
is published.

### What 1.4 may not change, and until when

- `recab install-unit --init ...`, `recipe repair-modes`, and the way an old Recipe starts the new one. They are called on
  the new root by 1.3's recab, by the start of the computer, and by 1.3's Recipe once its own file is replaced.
- The format of the records and of the journal, the answer of `recipe --system release-state --json`, and recupdate's note
  about an unfinished update. The new programs must be able to finish what 1.3 began. In that answer only the field `apps`
  may go: 1.3 reads it as optional.
- The default programs' recipes may not name our programs in `deps`. 1.3's Recipe would try to install those over the system
  files and stop.

**The end is 2027-07-01**, the support end that 1.3 itself declares. Until then a 1.3 computer can go straight to any
release. The first release after it drops the four app files, the rule for the apps' menu entries, and these three limits.
EmberOS goes the same way.

## 9. What you and your agent see

Which command does what. 

| You want to | Command |
| --- | --- |
| look for program updates now, as root | `recipe refresh`, then `recipe --system updates`. The second only reads, as today |
| install one | `recipe --system update recab`. It looks for the newest first, as for any program |
| look for a system release | `recupdate check` |
| install a system release | `recab update` (A/B) or `recupdate apply` (mutable) |

| Today | Then | Step |
| --- | --- | --- |
| `recupdate app-updates`, then `recipe --system update recab` | only the second | 1 |
| `recupdate check` names releases and programs | it names releases | 1 |
| The Recab and Updater apps say: run `recupdate app-updates` as root | they show system releases. Program updates are in the Recipe app, which can look for them itself. recmcp and the manuals follow | 1 |
| A program is "from the release" until its first update | `recipe --system installed` lists it with its version from the start | 2 |
| A Ginux fix waits for a system release | it comes with an update of Recipe | 2 |

Messages:

- Removing: `recab is part of this system and cannot be removed. Updates replace it.`
- The new version does not run: `recipe 0.7.0 does not start on this computer. Nothing was changed.`
- The other root is older: `recab 0.9.0 needs LevitateOS 1.4, and the other root (A) has 1.3. Run recab copy, then this
  again.`
- `recupdate app-updates` is gone. Its error names `recipe refresh`.

No new settings, no automatic installs, no new question.

## 10. What code disappears

| Where | Goes | Stays or moves |
| --- | --- | --- |
| recupdate, step 1 | `app_updates.rs` (704 lines) with its names, groups and titles, the command, its part of check and notice | the names go for good, and Recipe reads the signed index of section 5 instead; signatures and keys move to the shared library |
| Recipe, step 2 | the names and files of `TOOLS` and `APP_UPDATE_NAMES`, `take_tool`, `return_tools`, the special cases for "still in the base" (about ten places), the reader of recupdate's old folder | new: the signature on an index, the one rule of section 4, the try-out |
| Publisher, step 2 | its `TOOLS` list with paths, the recipe writer per tool, the split in `apps` and `more` | one way for all programs. Refusals for `/etc` and new services compare the two packages, as for groups today |
| Builder, step 2 | the system half of `LIVE_TOOLS`, `base_apps`, the per-program branches in `install-tools.rhai`, recguest's files in the base recipe | each program's archive carries its service files, as recweb's does today |
| Installer and AcornOCI, step 2 | copying the menu entry and icon per mode; our names in AcornOCI's removal list | the installer installs the app's package; AcornOCI leaves out packages |

**AcornOS** is on hold. Its file lists for OpenRC exist today and are copied into the recipes, so that its image can still
be made later. Nothing is built or tested for it. Its own channel file stays as it is.

## 11. How it is proven

No image is built for this alone. All checks run on an installed system.

1. **Step 1**, on a computer that crossed to 1.4: `recipe refresh` finds a program update and Recipe installs it.
   With test keys: a withdrawn key is refused, and a list past its date still works with a warning.
2. **Crossing, A/B:** a 1.3 takes 1.4, restarts and lists seven packages. An update is answered with `recab copy`; after
   that copy it installs one program and the Recab app. A folder of recipes with a `recab` 99 changes nothing.
3. **Crossing, mutable:** the same with the Updater app, with the power cut once while the base is written. 1.4's Recipe
   must install a real update, of itself too.
4. **An update of Recipe with another Ginux**, followed by one recipe that runs inside Ginux.
5. **A broken Recipe**, signed with a test key: refused before anything is written.
6. **A fresh A/B install of 1.4** lists the seven packages and the Recab app, and not the Updater.

2, 3 and 6 need the 1.4 release files, so they run on the release that is built anyway, before it is published. 1, 4 and 5
follow on the same machine. Until then all of it is untested.

## 12. To decide

**Decided by the owner, 2026-12-29: yes to all five suggestions.** And later that day: nothing more is published for 1.3. So step 1 comes with 1.4 too, and
the prices below that speak of updates for 1.3 in between no longer count.

**1. Step 1 now, and step 2 in 1.4?**
Recommended: **yes to both**. Step 1 takes away the overlap without waiting for an image. 1.4 is being made anyway.
Price: a few hundred lines are moved now and dropped with 1.4, and 1.4 waits until step 2 is written. If step 2 goes into
the release after 1.4, nothing breaks, but the lists stay and Ginux stays stuck for one more release.

**2. Does 1.3 still get program updates once 1.4 is out?**
Recommended: **no**. Who wants a fix takes 1.4, as the support policy already says.
Price: a security fix in one program then means a full system update for a 1.3 computer. Yes would keep the old lists, the
old publishing way and two forms of each recipe alive.

**3. Is the root key made before 1.4?**
Recommended: **yes**. Without it a withdrawn key does not count anywhere: no computer can refuse a stolen release key today.
Only a system release can bring the root key. So if it misses 1.4, it waits for the next one.
Price: your own work with the USB sticks and the paper copy, as `release-keys.md` describes. Nobody can do it for you.

**4. Do recupdate's fixed list of states and its sentences come along in step 1?**
This is not part of the uncoupling. `state-machine-audit.md` asks for it, and it touches the same files.
Recommended: **yes**, right after recupdate has lost the program updates. The apps, recmcp and recweb then change once.
Price: step 1 gets larger and comes out later. With a no, step 1 only moves the program updates.

**5. Does the compiler image stay in the system?**
Recommended: **yes**.
Price: a fix inside that image still needs a system release. As a package of its own, each change is a download of about 330
MB, and the approved smaller system update would have to be designed again.
