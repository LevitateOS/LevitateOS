# Releases and updates

Status: approved by the owner on 2026-11-15 (the decisions are in section 8).
Built and published: LevitateOS 1.0 and AcornOS 1.0 (2026-11-18), with
recupdate, `recab update`, `cargo xtask release publish` and the release
channel. The release gate has an `update` scenario (`testing/gate.toml`) for
`recab update` and `recupdate apply`, on LevitateOS and EmberOS with two roots
and with one; AcornOS joins once an AcornOS release of 1.2 or later is public.
No automated test drives the Updater. It answers `docs/product-handoff.md` §2.10 ("one
release-engineering track for all updates").

## 1. What a release is

After §2.4 an installed system has three layers:

1. the base (boots the machine, runs Recipe and recab);
2. the shipped software, installed by Recipe from group recipes (desktop,
   Firefox, audio, ...);
3. whatever the user installed through Recipe.

A release fixes layers 1 and 2 together, because they are generated from one
package snapshot (`cargo xtask base groups --check` proves base + groups = the
locked set). So a release of one OS is:

- the base tree, as one archive, with a list of every file and its SHA-256;
- the kernel and boot files for it;
- the revision of the recipes catalog whose group recipes match that base;
- the desktop apps build the `rec-apps` recipe pins;
- the ISO that installs exactly this.

Layer 3 is not part of a release. Recipe already updates what the user
installed.

## 2. One manifest, signed

Each release has one small file, `release.json`:

```json
{
  "os": "levitateos",
  "version": "1.4.1",
  "serial": 7,
  "date": "2026-12-01",
  "base":    { "url": "...", "sha256": "...", "size": 0 },
  "boot":    { "url": "...", "sha256": "...", "size": 0 },
  "iso":     { "url": "...", "sha256": "...", "size": 0 },
  "recipes": { "revision": "<git commit>", "index_sha256": "..." },
  "notes":   "https://levitateos.org/releases/levitateos/1.4.1"
}
```

- `serial` is a whole number that only goes up. Systems compare serials, never
  version text. A system refuses a manifest whose serial is lower than its own.
- `version` is `MAJOR.MINOR.PATCH` (`1.4.1`, `1.5.0`, never `1.5`); the full
  rule is in `docs/release-runbook.md`, section 1. A fix in one of our own
  programs is an update of that program and leaves `version` alone.
- `release.json.sig` holds Ed25519 signatures over the file, one per line;
  one line that verifies with a trusted key that is not withdrawn is enough.
  Everything else is trusted only through the SHA-256 values inside the signed
  file.
- The public keys ship in the base (`/usr/share/levitate/release-keys/`). The
  folder may hold more than one key, so a key can be replaced: a release signed
  by the old key brings the new one. `<name>.pub` is a release key;
  `<name>.root.pub` is a root key, kept offline, that signs the list of
  withdrawn keys (`revoked.json`, section 4) and a release only to recover.
- The manifest also records `keys` (the public keys its base trusts, by name)
  and `source` (`commit`, `dirty`, `submodules`: the tree it was built from;
  the release build refuses a tree with changes unless `--allow-dirty`).
- The private keys are never in CI and never in a repository. Release 1.1 is
  signed with today's key `2026-11`, a plain file on the owner's machine, and
  carries no root key and no list of withdrawn keys. After 1.1 the keys are
  encrypted with a passphrase and opened only by the signer
  `levitate-release-key`. How they are made, kept and used:
  `docs/release-keys.md`.

## 3. Built

A build starts only when nothing of our own is out of date, and the RPM and apk packages and the
programs in the recipes are the newest (on the development computer it makes them so first): the recipes pin the current prebuilts, the tree is committed and its submodules are at
their pins, each repository is the tip of its remote, `docs/requested.toml` has no open request,
and no package lock or recipe is behind. A newer kernel stops nothing. Whether they are the newest
and a commit is the tip of its remotes is asked at the start of every new build, and holds for 12 hours when
that build is tried again and for 3 days in a gate run (recorded in the git directory that all worktrees
share); the rest is checked every time. So a new package or a push never stops a build or gate under
way; it goes into the next release, and `release publish` lists what the remote gained after
the released commit. A HEAD at a tag skips those comparisons, to rebuild a release.

`cargo xtask build release <distro>` already builds the ISO. It gains one last
step that writes the base archive, the boot files and an unsigned
`release.json` next to the ISO. A second command signs and publishes:

```
cargo xtask release publish <distro>
```

Its first step, `gate`, publishes only a release folder a clean, finished
release-level report of the local gate (`cargo xtask gate run --level release`)
built and passed, with the hardware records its kind needs, and writes
`verification` {gate, kind, report, commit} into the signed manifest (and
`tested_commit`, when the report checked a later commit that differs only in
test code);
`--allow-missing-hardware "<reason>"` waives only absent hardware records (the
gate report must still pass, and invalid hardware records still refuse) and
records the reason and missing machines in `verification.hardware`
(docs/production-readiness-designs/21-testing-and-ci.md, part 4). It
then checks the release's provenance and serial, signs with the owner's key
through the installed signer (one passphrase for the whole run), verifies the
signatures, uploads the files, moves the channel pointer (section 4) last and
reads it back as systems will. It is resumable, like `kernel publish`, and
never changes a release the channel already shows. `--dry-run` sends nothing;
`--prepare DIR` / `--signatures DIR` sign on an offline machine. The other
commands: `release refresh` (re-sign the channels before they expire),
`release status`, `release resign` (add a signature to a published release)
and `release revoke` (the list of withdrawn keys). Details:
`docs/release-keys.md`. Releases are
built locally, as all products are; CI keeps to quick checks.

`cargo xtask build release <distro>` builds two products from the same
parts: `release`, the medium that is published, and `test-release`, the same
rootfs, overlay and release set with a test initramfs (serial test profile,
sshd, the `BOOT_INJECT` reader) that the desktop scenarios boot. Only the
`release` run directory holds the update release, and `release publish`
reads only `release` runs. Release media carry no test hooks: the combiner
checks every `release` ISO, and `release publish` checks it again before
uploading (`--allow-test-hooks` publishes anyway and records `"test_hooks":
true` in the signed manifest; the release notes must then say so). The
`release-media` scenario boots the real release ISO and proves it.

## 4. Published and found

- Files: GitHub releases in one public repository, `LevitateOS/releases`, one
  release per OS and serial (`levitateos-7`). Same pattern as
  `LevitateOS/prebuilt`.
- Channel pointer: one signed file per OS in that repository,
  `channels/<os>/stable.json` (+ `.sig`), which is a copy of the newest
  `release.json`. An installed system reads only this file to learn whether
  something newer exists. Recipe reads its index the same way today.
- One channel, `stable`. More channels are not built until they are needed.
- `stable.json` carries `"channel": {"name": "stable", "issued": "<RFC 3339>",
  "expires": "<RFC 3339>"}`, 45 days apart, inside the signed bytes. The owner
  re-signs it monthly (`cargo xtask release refresh all`). A system warns, and
  never refuses, when the channel is expired, older than one it saw before,
  dated after its own clock, or has no dates: someone may be hiding newer
  releases from it. `release.json` itself has no `channel` object.
- Newer versions of our own programs and of Firefox between releases (section 8, items 7 to 9)
  are in a second signed file beside the channel's, `channels/<os>/programs/index.json`, with the
  recipes it names (its form is in section 10). `release publish` puts the release's list in the same push as
  `stable.json`, and `release app-update` adds one program. `release refresh` gives both files new
  dates in one push: the list has its own end date, also 45 days. Every new list gets the next
  number and keeps the entries of the one before. `release resign <os>-programs`
  adds a signature to it, `release revoke --add` refuses a key that alone signed one, and
  `release status` shows it. `app_updates` in `stable.json` is what 1.3 and older
  read (section 10); nothing is added to it any more.
- Withdrawn keys: `channels/revoked.json` (+ `.sig`), `{"kind": "revoked", "schema": 1,
  "serial": N, "date": "YYYY-MM-DD", "revoked": [{"name", "key", "reason"}]}`,
  signed by a root key. The `kind` field separates the list from a release manifest: a
  release manifest is never a revocation list. Systems join three lists: the floor in their base
  (`/usr/share/levitate/release-keys/revoked.json`), the newest list they
  verified before (`/var/lib/recupdate/revoked.signed`, the list with its
  signature), and the published one.
  A list with a lower serial than one already known, or not signed by a root
  key, is ignored and reported; an entry naming a root key is ignored.
- A release may carry `bridge.json` + `.sig`: a byte copy of its
  `release.json` signed by an old key alone, for 1.0 systems after that key's
  lines were replaced (`release resign --replace NAME --bridge`).

An installed system records what it runs in `/usr/lib/levitate/release.json`
(the manifest it was built from).

## 5. One program does the checking

A new small tool, `recupdate`, is the only code that reads the channel of system releases. (The
list of program updates is Recipe's, with the same code for signatures, `tools/recipe/signed/`.)

- `recupdate check [--json]`: fetch the channel file, verify the signature and
  the serial, say whether a newer release exists. Needs no privileges.
- `recupdate fetch`: download the release's files into `/var/cache/recupdate`
  and verify each SHA-256. Interrupted downloads resume.

It has no window and decides nothing. recab, the mutable updater and the three
apps all call it, so there is one updater, not five.

A check happens when the user presses "Check for updates", and once a day by
a timer. The daily check only shows a notice that a release exists. It never
downloads or installs anything.

## 6. Applying an update: the base is a Recipe package

This is the central choice. Recipe already has an engine that writes a set of
files into a root, records each file's digest in a receipt, replaces a
package's old files with its new ones, keeps configuration the administrator
edited (and puts the new version beside it), and refuses to overwrite files it
does not own. The shipped software uses it after §2.4.

The proposal: the base becomes one more entry in that receipt, named `base`.
It cannot be removed, and only a signed release can replace it. An update then
is one Recipe operation on a root:

1. replace `base` with the new release's base tree;
2. install the release's revision of every group recipe the root holds;
3. run the root's effects recipe once.

The same operation serves both kinds of installation. Only the root differs.

### (a) A/B, through recab

`recab update`, and a "Check for updates" button on the recab app's one page:

1. `recupdate fetch`.
2. Bring the other root up to date with the booted one (`recab merge`); what
   the other root has of its own is kept.
3. Recipe applies the update to the other root (the three steps above).
4. recab writes the new boot files for the other root's boot entry.
5. `recab boot-other`: the next start uses the other root once.

Nothing touches the booted root. If the download or the apply is interrupted,
the next try starts again with the same copy. If the updated root does
not start, the machine boots the previous root again: that is the existing
rule, with nothing added for updates.

Step 3 is done by the Recipe of the running system, and Recipe up to 0.2.0 (in
1.0) loses the set-user-ID and set-group-ID bits of the files it writes: `sudo`,
`su`, `pkexec`. The boot files of step 4 are the new release's, and its
initramfs has the new root's own Recipe give the bits back once, before the root
is locked (`recipe --system --root / repair-modes`; `tools/recinit/README.md`).
The other root is looked through when it boots itself.

### (b) Mutable, through its own updater app

A mutable system has one root, so the same Recipe operation applies to `/`:

1. `recupdate fetch` (the three archives are downloaded and verified before any
   file changes; the changed groups' packages are downloaded by Recipe during the
   apply and need the network).
2. Recipe applies the update to the running root. Running programs keep their
   old files until they restart, so the app asks for a restart at the end.
3. The new kernel is added as the default boot entry, and the previous kernel
   stays as a second entry.

The new entry's initramfs is the new release's, so the repair described under
(a) runs at the restart here too. Between an update from 1.0 and that restart
`sudo` does not work, and the previous kernel's entry has no repair.

If the apply is interrupted (power loss), Recipe's record of what it was doing
lets the next run finish it; the updater offers that on its first screen. A
mutable system has no second root to fall back to. That is what choosing
mutable means, and the app says so before the first update. The previous
kernel entry is the only fallback it has.

The mutable updater is its own small app (`tools/gui`). Its program, like
the recab app's and recab itself, is in the base of every system, so every
update replaces it; only its launcher is installed on mutable installs, the
mirror image of how the recab app's launcher reaches only A/B installs.
Whether a system is A/B is read from its root marker
(`/usr/lib/recab/immutable`), recab's installation record or the kernel option
`recab.immutable`, never from whether `/usr/bin/recab` exists.

After an update, the new base checks itself at its first boot: `recupdate
after-update` runs `recipe --system check-libraries` once per serial and
lists every installed program that needs a library the new base no longer
has, with Recipe's way forward; the user session shows one notice per entry.
This matters most after a base move (AcornOS from one Alpine branch to the
next).

### Updating from 1.0 takes two steps

1.0's Recipe takes its own damage for an administrator's edit: it refuses to
replace a group's file that lost its set-user-ID bit (`pkexec`, `Xorg.wrap`), and
the update would stop between the base and the boot files. So it never touches a
group. Every release carries its group recipes in `usr/lib/recipe/system-recipes/`
and ships `usr/lib/recipe/release-recipes/`, the folder 1.0's Recipe reads them
from, empty. That Recipe then says of each group "not in the release's recipes; it
stays as it is", and the update is:

1. **With 1.0's tools**, as (a) or (b): the new base and the new boot files. The
   machine restarts into the new base with the groups of 1.0, and the initramfs
   gives every file its lost bit back, in the base and in the groups.
2. **With the new tools**, the same update action again (`recab update`, or
   `recupdate apply`), and a restart. The fixed Recipe writes the base once more,
   because 1.0's left files to the groups that the new base has newer, and updates
   the groups.

A root's release is **partly installed** while the root holds a package that a
release's recipe made and the root's own release carries another recipe of that
name (`recipe --system release-state`). Only while that is so, or while an
interrupted `apply-release` has not finished, is the installed serial accepted
again without `--reinstall`; a complete release is up to date. The same rule
lets an interrupted mutable update go on after its base is written.

`recupdate check` names the programs that are left, the notice at login, the
Updater, the Recab app and recweb say "partly installed" and offer the update, and
nothing starts by itself. When the channel cannot be reached, the second step uses
the release the first one downloaded, its signature and hashes checked again; the
groups' packages still come from their pinned addresses, the mirror or a cache.
Until the second step, Recipe refuses to install, update or remove a program
when that would change one of the groups that are left, and says to finish the
update first. A change waiting in Recipe's A/B record is written after the groups
there (before the base in any other update). A group the release does not have stays as it is. A group whose file
the person edited stops the second step with the file's name, as in any update;
the rest is updated, and the release stays partly installed until that is solved.

Between the two steps the new base's Recab app and Updater run on the Qt of 1.0's
groups, which is older than the one they were built with. They are built without
Qt's version mark (`QT_NO_VERSION_TAGGING`) so that glibc loads them there. The
notice at login names the command as well.

A new install is complete at once, and an update between releases from 1.1 on is
one step.

### (c) The apps themselves

Recipe, Recdirstat and the recab app each get a "Check for updates" button.
The button calls `recupdate check` and shows the same answer the system
updater would. The apps are part of the release (`rec-apps` is a group recipe),
so a newer app arrives with the release that carries it, through (a) or (b).
There is no separate app updater. Between releases Firefox and our own programs change
through the signed list of program updates (section 8, items 7 to 9): `recipe refresh system` or the
daily check fetches it, and `recipe --system update NAME` or the Recipe app installs from it.

On other distributions, where Recipe is installed standalone
(`docs/recipe-standalone-release.md`), the same button reads a channel file for
Recipe alone and Recipe replaces its own files.

## 7. What is deliberately left out

- Downloading only what changed. The first version downloads the whole base
  archive. Fetching only the changed packages is possible later without
  changing the manifest's meaning.
- Automatic installation. Nothing is ever downloaded or applied without the
  user asking.
- Channels other than `stable`, and downgrades.

## 8. Decisions (the owner, 2026-11-15)

1. **The base is a Recipe package** (section 6). One engine updates the base
   and the shipped software on A/B and on mutable installs.
2. **Releases live in a new public repository, `LevitateOS/releases`.**
3. **Version names are `MAJOR.MINOR.PATCH`** (`1.4.1`, `1.5.0`), chosen by the
   owner per release; the rule is in `docs/release-runbook.md`, section 1. The
   serial does the comparing.
4. **Checking: on the button, and once a day with a notice and nothing more.**
5. **The signing key is one Ed25519 key in a file on the owner's machine.**
6. **App buttons show the system release** that carries the newer app. Apps
   are not published or updated on their own (the exceptions: Firefox, item 7, and our own programs, items 8 and 9).
7. **System groups change only with a release.** Each release carries its own
   copy of the recipes pinned to its package snapshot or making up the system
   (every package group for its OS, apps such as konsole included, every other
   `system` or `library` recipe, and all their dependencies), in the base at
   `/usr/lib/recipe/system-recipes/`, and a system uses
   that copy: to install a group later, and to decide that nothing newer is
   offered between releases. A public source's copy never updates a system group
   on an installed system. Apps and tools keep updating from their recipe,
   shipped or your own.

   *Amended by the owner on 2026-12-21* (and on 2026-12-26 for our own groups, item 9):
   Firefox, and only Firefox, may also change
   between releases, through an update signed with the release key, because Mozilla
   ships about every two weeks and our releases are monthly. The update is in the
   signed list of program updates, so it has the release's checks (signature, withdrawn keys,
   number, OS). No name is fixed in Recipe: a program of the system is installed from the release or
   from this list and from nowhere else. The number never goes down. Everything it needs still comes from the installed release.
   The daily check downloads its recipe (a few KiB) and shows a notice. The browser
   itself is downloaded and installed only when the person, or their agent, asks.
8. **Each of our own rec* tools updates by itself between releases** (the owner,
   2026-12-22). A person takes one tool's fix without waiting for a system release, except
   when that version requires one. The tools: `recipe`, `recab`, `recupdate`, `recmcp`,
   `recboot`, `recagent`, and the Recab and Updater apps (`recab-gui`, `updater-gui`). It is
   the way of item 7, `cargo xtask release app-update DISTRO TOOL`, with these differences:
   - **The files come from `LevitateOS/prebuilt`, the choice from the signed channel.** The
     recipe in the channel names one archive with its SHA-256. An installed system never looks
     in that repository for a newest build: it holds development builds, and their checksums
     come from the same place as the files.
   - **Each is a package of its own from release 1.4 on** (`own-programs-as-packages.md`), and an
     update is the same package with a higher version: the program's own recipe, filled in by the
     code that also fills it in for a system. The publisher makes the archive, uploads it to
     `LevitateOS/prebuilt` and holds a copy on the mirror before the list names it.
   - **A version is needed.** The publisher refuses one that is not higher than what systems
     have. The apps have no version of their own: theirs is the time of their last commit.
   - **`min_serial`** says from which release on an update works, so a computer that has not
     taken the newest release still gets it (`--from-serial N`). Without it, only the release
     the channel names.
   - **Its own files under `/usr` travel with it**, because they are in the package.
   - **Whether it fits is tried, not read from the text.** The publisher has Recipe make the
     package of each release the update is for, that of the update before it and the new one, and
     compares them. It refuses a recipe that starts a program: such an update only unpacks what we made.
   - **When it requires a system release, it is refused**, and the refusal names which of the three
     cases below it is: a changed file under `/etc`, a new or a dropped service, an account or a
     file beside the release keys (2), or an app built for other libraries (3).
     There is no way to publish without the change: it comes with the next system release.
   - **Another Ginux** in an update of Recipe goes out only with `--ginux-tried-on N`: somebody
     ran a recipe on an installed system of release N, the oldest the update is for, with this update and
     that release's compiler image.
   - **A tool that needs a newer version of another** says so in the file `UPDATE-NEEDS` in its
     folder (the app's folder for an app), a line `NAME VERSION` each. The other's update must
     be published first and becomes a dependency of the signed recipe: Recipe installs both in
     one change, or neither.
     A need names a tool that every system has only. A program of item 9 is not on every computer, and
     a dependency would install it: the tool must do without it where it is absent.
   - A new release may not bring an older tool than an update did (`release publish`).

9. **Our programs that are a group update by themselves too** (the owner, 2026-12-26):
   `rec-apps` (the Recipe and Recdirstat apps, one archive and so one update), `web-console`
   (recweb), `login-screen` (reclogin) and `firewall` (recfirewall).
   BLOODLOSS has them as `rec-apps-bloodloss`, `web-console-bloodloss`, `login-screen-bloodloss` and
   `firewall-bloodloss`, with the Blood ports of `blood/`; their version is in `package.blood`.
   `cargo xtask release app-update DISTRO GROUP`. It is Firefox's way (item 7), not that of
   item 8:
   - **The update is the group's whole recipe**, this tree's, with the archive of
     `LevitateOS/prebuilt` for this tree's source and the distribution packages the release
     pins. The package keeps its name, so it owns its files before and after. `remove` takes
     all of them, `recipe --system install NAME` after it takes the update again while one is
     kept, and the next release's recipe replaces it.
   - **A computer without the group is offered nothing**, and `update` does not install it.
   - **Whether it fits is tried, not read from the text.** The publisher has Recipe make the
     release's tree and the new one. Other distribution packages or groups below it (case 1),
     a difference in `/etc`, in what starts with the computer or in the accounts (case 2), or
     other libraries (case 3) refuse it. A release that does not have the program yet refuses
     it too: recfirewall comes first with a system release.
   - **Nothing is restarted.** On an A/B system the change is in the other root and counts
     after the restart. On a mutable one a running service keeps the program it was started with,
     and Recipe says so: recweb takes the new one the next time its socket starts it, reclogin
     and recfirewall with the next start of the computer. recfirewall's service is also started
     again by the next `recfirewall change` or `load`, and the rules stay in the kernel
     meanwhile. So no session ends, and there is no moment without firewall rules.

   **Computers of 1.3 and older** do not read the list, and nothing more is published for them:
   their way to newer programs is release 1.4.

### When a change needs a system release

The owner decided this on 2026-12-26. **Every change ships as an update of its own program.**
It needs a system release (a new OS version) only when the answer to one of these is yes:

1. Does it change what we take from Fedora, Rocky or Alpine, or the kernel or how the
   computer starts? Those are tested together, as one set.
2. Does it add, replace or remove a part of the system itself, such as a new service that
   starts with the computer?
3. Would the program not work on the installed release, because it needs something that only
   a newer one has?

The size of a change says nothing: a large feature in Recipe is an update of Recipe, and one
changed line of the kernel's settings is a system release. A change to the installer alone
needs a new image and nothing on installed computers.

Before 3 is answered with yes, look whether the program can offer the new part only where
what it needs is installed. One feature must not hold back the program's other fixes: recmcp
and the apps show the firewall only where recfirewall is.

| Example | Ships as |
| --- | --- |
| a fix or a feature in Recipe | an update of Recipe |
| a new page in Recab | an update of the Recab app |
| recfirewall in place of firewalld | a system release, once |
| later fixes of recfirewall | an update of recfirewall |
| a changed service file or menu entry of one of our programs, under `/usr` | an update of that program |
| a changed file under `/etc`, or a new service | a system release |

Never put a change into "the next release" without naming which of the three applies.

## 9. Order of work

1. Manifest, signing and `release publish` in xtask; the public key in the base.
2. `recupdate` (check, fetch).
3. Recipe: the `base` entry and the update operation on a root.
4. `recab update` and the recab app's button.
5. The mutable updater app and its boot-entry step.
6. The three apps' buttons.

None of these steps needs an image build to be written. The first real proof
is two releases of one OS and an update from the first to the second, which
needs the owner's build go.

## 10. Interfaces (fixed, so the parts can be written side by side)

Files:

| What | Where |
| --- | --- |
| The release an installed system runs | `/usr/lib/levitate/release.json` (the manifest it was built from) |
| Public keys | `/usr/share/levitate/release-keys/*.pub` |
| Channel pointer | `https://raw.githubusercontent.com/LevitateOS/releases/main/channels/<os>/stable.json` and `.sig` |
| Fetched release | `/var/cache/recupdate/<serial>/` holding `release.json`, `release.json.sig`, `base.tar.zst`, `boot.tar.zst`, `recipes.tar.zst` |
| Last daily check | `/var/lib/recupdate/available.json` (world-readable; the answer of the last `check`) |
| Signed lists of program updates kept | `/var/lib/recipe/signed/<number>/`: `index.json`, `index.json.sig` and `NAME.rhai` of each program that is newer than the installed one. `/var/lib/recipe/signed/seen.json` remembers the highest number seen, `{"number","signer","sha256"}`. A folder stays while a root has a program from it |
| The programs of ours in the base, and their files | `/usr/lib/recipe/own-programs.json` (a base file; its form: "The list of a system's own programs" in `tools/recipe/docs/recipe-format.md`) |
| The signed list of program updates | `https://raw.githubusercontent.com/LevitateOS/releases/main/channels/<os>/programs/index.json` and `.sig`, with the recipes beside it |
| The release's group recipes | `/usr/lib/recipe/system-recipes/<name>.rhai` (base files; the same recipes as `recipes.tar.zst`). `/usr/lib/recipe/release-recipes/`, their place in 1.0, is an empty folder in every later release (section 6, "Updating from 1.0 takes two steps") |

Manifest additions to section 2: `"schema": 1`, and `recipes` is an archive
like the others: `{ "url", "sha256", "size", "revision" }`. It holds the group
recipes of this release.

Channel file only, optional, read by 1.3 and older; nothing is added to it any more, and the channel
of 1.4 has none. At most 64 KiB with the rest of the file:
`"app_updates": {"number": N, "apps": [{"name": "firefox", "app_version": "162.0.2",
"date": "YYYY-MM-DD", "notes": "<advisory URL, or empty>", "files": [{"path":
"firefox.rhai", "text": "..."}, {"path": "firefox.pins", "text": "..."}]}]}`.
`number` only goes up for one OS and serial. Exactly those two files (without the pins for a
program that pins no packages), each once, at most 32 KiB. `min_serial` is the oldest release
it is for. A group without pins (`rec-apps`, `web-console`, `login-screen`) also has
`version`, its recipe's. An app of another name is left out and reported; any other fault refuses
the whole set, and what a computer kept before stays.
`"more": [...]`, beside `apps` and written the same way, is read from recupdate 0.4.0 on and
counts before an entry of the same name in `apps` (section 8, item 9).
A system release empties the lists. A computer still on the earlier
release keeps the updates it has not installed: a later set for its release is kept together
with them, when the same key signed both.

The signed list of program updates is an ordinary recipe index (what `recipe index` writes)
with a few fields more. One entry in full; `about`, `needs` and the other fields of an ordinary
entry are as in the index of any source:

```json
{
  "schema_version": 1,
  "kind": "programs",
  "os": "levitateos",
  "number": 12,
  "serial": 6,
  "issued": "2027-01-20T09:00:00Z",
  "expires": "2027-03-06T09:00:00Z",
  "source": {
    "name": "system",
    "title": "LevitateOS",
    "about": "Updates of the programs of LevitateOS",
    "address": "https://github.com/LevitateOS/releases",
    "keeper": "LevitateOS",
    "uses": []
  },
  "commit": "3f786850e387550fdab836ed7e6dc881de23001b",
  "recipes": [
    {
      "name": "recab",
      "version": "0.9.1",
      "description": "Two roots, so that a change can be undone",
      "about": {"kind": "system", "part_of_system": true},
      "needs": {"network": ["github.com:443"], "outputs": {"system": "directory"}},
      "files": [{
        "path": "recab.rhai",
        "sha256": "9b74c9897bac770ffc029102a200c5de11d1a4c5f7f5c6a2d8e3b1a0f9e8d7c6",
        "bytes": 1204
      }],
      "date": "2027-01-20",
      "notes": "https://github.com/LevitateOS/recab/releases/tag/v0.9.1",
      "min_serial": 6
    }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `kind` | `programs`, so that no other signed file passes for this list |
| `os` | the os-release `ID` of the system it is for |
| `number` | goes up with every list, also across releases |
| `serial` | the newest system release when the list was made |
| `issued`, `expires` | UTC, `YYYY-MM-DDTHH:MM:SSZ` |
| `source.name` | `system`, the source it belongs to |
| `commit` | of `LevitateOS/releases`, where the recipes are as the list names them |
| `date`, `notes`, `min_serial` of an entry | the day it was published (`YYYY-MM-DD`), an `https://` address or empty, and the serial of the oldest release it works on |

All of them are required. Another field beside these at the top, another `kind` or `schema_version`,
or a value of another form refuses the whole list. Recipe's reader is `catalog::programs`.

Signatures: Ed25519 over the exact bytes of the file. A `.sig` file is one or
more lines, each a 64-byte signature in base64. 1.0 systems read only the
first line, so publish and refresh keep one line until the cut-off in
`distro/keys/release/README.md` is set. A `.pub` file is the 32-byte public key
in base64 and a newline. The private key file is an `age`-encrypted seed,
opened only by `levitate-release-key`; `cargo xtask release` names it with
`--key` or `LEVITATE_RELEASE_KEY` (default: the one `*.age` in
`~/.config/levitate/release-keys/`) and never reads it (`docs/release-keys.md`).
A manifest is accepted when a line of its `.sig` verifies with a key in the
keys folder that no list of withdrawn keys names, its `os` is this system's
os-release `ID`, and its `serial` is not lower than the installed one.

`recupdate` (test overrides: `RECUPDATE_CHANNEL_URL`, `RECUPDATE_KEYS_DIR`,
`RECUPDATE_RELEASE_FILE`, `RECUPDATE_CACHE_DIR`, `RECUPDATE_STATE_DIR`,
`RECUPDATE_CONFIG`, `RECUPDATE_REVOCATION_URL`). Gates and their overrides, on every command:
`--skip-revocation-check` / `RECUPDATE_SKIP_REVOCATION_CHECK=1` (`apply` and
`fetch` refuse when the published list of withdrawn keys cannot be checked;
this goes on with the lists the system has), and `--trust-revoked-key NAME` /
`RECUPDATE_TRUST_REVOKED_KEY=NAME` (accepts one withdrawn key, with a warning
each time). `check`, `notice` and `fetch-parts` try the list and go on without
it; `fetch-parts --from` and a resumed `apply` use only the lists on disk. A
404 for the list counts as checked only when the system knows no list yet.

- `recupdate check [--json]`: no privileges. JSON:
  `{"schema":1,"os":"levitateos","installed":{"version":"1.0","serial":3},
  "available":null | {"version":"1.1","serial":4,"date":"2026-12-01","notes":"<url>","download_bytes":123,"unfinished":[]},
  "interrupted":null | {"version":"1.1","serial":4},
  "automatic":true | false,
  "checked_at":"<RFC 3339>",
  "channel":{"issued":"<RFC 3339>","expires":"<RFC 3339>","signer":"2026-11",
  "stale":null | {"reason":"<text>","since":"<RFC 3339>"|null,"message":"<text for the user>"}},
  "revocations":"checked" | "unchecked",
  "revocation_list":{"date":"<date of the newest list known>","notes":["<ignored list or entry>"]}}`,
  and the two words of `tools/recupdate/docs/states.md`. `interrupted` names a release whose `apply`
  on a mutable install did not finish; running `apply` again finishes it. `available` with the
  installed serial is the installed release itself, only partly installed, and `unfinished` names its
  programs that still have to be updated (`[]` for a newer release; a recupdate before 1.1 writes no such
  field). `date` and `notes` are then null when the release's files are gone, and `download_bytes` counts
  what is not downloaded yet. A newer release takes its place. `channel` is null when the
  channel could not be reached and the answer comes from the downloaded release. `automatic` is
  false while `/etc/recupdate.conf` says `check = off` (`RECUPDATE_CONFIG` names another
  file for tests); the field says whether the daily check runs, not whether this run was
  automatic. A settings file that `check` cannot read counts as on (it runs
  unprivileged); `notice` reports the fault.
  Exit 0 whether or not something is available;
  non-zero with the reason on stderr when the check itself failed.
- `recupdate fetch [--json] [--serial N] [--full]`: root. Downloads and verifies into the cache
  folder; resumes partial files. `--serial N` requires the fetched release to match serial `N`
  (used by `recab update`). `--full` forces the complete `base.tar.zst` instead of skipping an
  unchanged compiler-image tail. Emits `{"event":"note","text":"..."}` for stale warnings and
  includes `"folder"` in `done`. It refuses the installed serial, unless that release is only
  partly installed or `--reinstall` is given. With `--json`, JSON lines (below).
- `recupdate notice`: root, run once a day by a timer (systemd) or a periodic
  job (OpenRC): runs the check and writes `available.json`. It reads
  `/etc/recupdate.conf` first (mode 0644, so the unprivileged `check` can read it too):
  `check = off` prints one line on stderr, touches no network and exits 0, writing no report
  when there is none and rewriting an existing `available.json` with `"automatic": false`.
  When the channel is refused (bad signature, withdrawn key, wrong serial), it
  writes a report with `"channel":{"error":"<text>"}`; when the network or the
  server is down, it keeps the last report, sets its `automatic` again and adds
  `"attempted_at"`. With `--retry`, which the systemd service and the hourly job pass, it
  then exits 75 if the channel could not be reached, and the service (after 10 minutes) or
  the job (the next hour) tries again; without it the exit code is 0. After its own look, whatever
  that found, it starts `recipe refresh system`; when that ends with 75, `--retry` exits 75 too.
- `recupdate app-updates`: ends with an error that names `recipe refresh`.
- `recupdate notify-user`: run at session start for each user: reads
  `available.json` and sends one desktop notification per new serial, one for a
  partly installed release, and one per new channel error or stale reason. Then it starts
  `recipe notify-user`.
- `recupdate apply [--json]`: root, mutable installs only (refuses on A/B and
  names `recab update`): fetch if needed, then Recipe applies the release to
  `/`, then the new kernel becomes the default boot entry and the previous one
  stays as the second entry. It finds `recipe` on `PATH` before it writes
  anything and runs it by the path found; a resume with only the boot step left does not
  need it. It takes no program override. An interrupted apply takes a newer release from the
  channel in place of the recorded one, once it is downloaded; otherwise it finishes the
  recorded one.

`recab update [--json]`: root, A/B only: `recupdate fetch`, `recab merge`,
Recipe applies the release to the other root, boot files for the other root's
entry, `recab boot-other`. It finds `recupdate` and `recipe` on `PATH` before
anything starts, runs them by the paths found and takes no program overrides
(tools/recab REQ-7). The two root tools resolve programs the same way: a test
that wants other copies puts a folder first on `PATH`
(`sudo env PATH=/tmp/stand-ins:/usr/sbin:/usr/bin recupdate apply`), and nothing
in either tool reads a variable that names a program.

Recipe, for program updates (test override: `RECIPE_PROGRAMS_URL`, the address of the index,
with the recipes beside it; the keys, the withdrawn keys and the two overrides are those of
`recupdate`, with the same variables):

- `recipe refresh system`: root. Fetches the signed list, checks it and keeps it with the recipes
  that are newer than what is installed. JSON: `{"schema_version":1,"channel":true,"number":12 |
  null,"new":true,"issued":"<RFC 3339>" | null,"expires":"<RFC 3339>" | null,"stale":false,
  "updates":[{"name":"recab","from":"0.9.0","to":"0.9.1","date":"YYYY-MM-DD","notes":"<url>",
  "needs_release":false}]}`. `channel` is false where there is no release or no release key; `number`
  is null when there is no list. Exit 75 when nothing answered, another non-zero status when the
  list was refused; the list from before stays in both cases.
- `recipe notify-user`: each user. One desktop notification of the updates that wait; no network.

Recipe: `recipe --system [--root DIR] apply-release <fetched release folder>`.
It replaces the entry `base` from `base.tar.zst`, installs the release's
revision of every group recipe the root holds from the new base's
`usr/lib/recipe/system-recipes/` (else `recipes.tar.zst`), runs the
effects once, and writes the root's `usr/lib/levitate/release.json`. It checks
each archive against the manifest's SHA-256 itself; it does not check the
signature (the callers above did, and the folder is root-owned). A serial that is
not newer is refused, unless it is the installed one and not complete, or
`--reinstall` is given. `recipe --system [--root DIR] release-state --json` says
which: `{"schema_version":1,"root":"/","os":"levitateos","version":"1.1","serial":2,
"unfinished":["desktop-libs"],"complete":false}`.

For a program the signed list has in a newer version, Recipe takes the recipe kept from that list
before the target root's `system-recipes`; what it needs still comes from the release. A program
update, kept or installed, never makes a release incomplete. A newer release's `apply-release` keeps
a program of ours that is newer than the release's own, as long as the key that signed it counts
there (`own-programs-as-packages.md`, section 7), and takes the release's copy of every other.
Applying the same serial again leaves an installed update as it is.

JSON lines, the same for `recupdate fetch|apply --json` and
`recab update --json`, one object per line on stdout:

- `{"event":"step","n":2,"of":5,"text":"Copying the booted root"}`
- `{"event":"progress","done":123,"total":456}` (bytes of the current step)
- `{"event":"done","restart_needed":true,"version":"1.1","serial":4}`
- `{"event":"failed","error":"<one line>"}` followed by a non-zero exit

## 11. Category parts: the ISO stays small, the installer downloads the rest

Decided by the owner on 2026-11-18. The desktop ISOs were over 2 GiB (LevitateOS:
system image 1031 MiB plus the release overlay 1227 MiB, nearly all of it the
default software set's package cache; AcornOS about 1.8 GiB) and GitHub release
assets stop at 2 GiB. Splitting the ISO into numbered pieces was rejected. The
package cache is cut by **category** instead and taken out of the ISO.

- The ISO carries the system, the live session, the installer and the default
  set's recipes and list, with no package cache. It is well under 2 GiB.
- A **category** is a named group of the variant's `[desktop].recipes` (for
  example `desktop`, `browser`, `fonts`, `hardware`, `apps`; the grouping is
  declared per variant in `distro.toml`). Each category becomes one **part**:
  `parts-<category>.tar.zst`, the package-cache files its recipes pin. A cache
  file lives in exactly one part (the first category that needs it, so parts do
  not overlap) and every part is under 1.5 GiB; the build fails above that.
- The signed manifest lists them: `"parts": [{"name","category","url","sha256","size"}]`
  beside `base`, `boot`, `recipes` and `iso`. `publish` uploads each part as an
  asset of the same release (`levitateos-<serial>` in `LevitateOS/releases`),
  next to the ISO. That is where the downloadable parts live.
- During installation, recsetup's software step first fetches the parts the
  chosen default set needs, then Recipe installs from the cache as before. The
  fetch is `recupdate fetch-parts`: it reads the release the live medium was
  built from (`/usr/lib/levitate/release.json` names the serial), downloads that
  release's `release.json` and `.sig` from the release's own assets (never the
  channel pointer, which may already name a newer release), verifies the
  signature with the keys on the medium, then downloads and verifies each part
  into the cache and unpacks it into `RECIPE_CACHE_DIR`. Interrupted downloads
  resume. A part already present with the right hash is not fetched again.
- The live session needs a network for this (NetworkManager is in the live
  overlay already). Without one the installer says which parts are missing and
  what size they are, and offers a folder to read them from, for a person who
  downloaded the parts beforehand.
- Everything else stays: nothing is installed or applied without the person
  starting it, no AI is involved, and a changed part changes only the hash in
  the manifest. `recupdate apply` and `recab update` are not changed: they take
  recipes from `recipes.tar.zst` and files from the same cache mechanism.

## 12. Source offer: the source store, SOURCES.txt and the licence files

Design: `docs/production-readiness-designs/04-source-and-licence-compliance.md`.

- **The source store.** The complete corresponding source of every release is published at
  `https://github.com/LevitateOS/sources`: GitHub release assets in "bucket" releases `bucket-<os>-<serial>` (then
  `-2`, `-3` once a bucket holds 900 assets), plus one git file, `index.tsv` (`sha256 size asset bucket
  first-release`, one line per stored copy). Asset names carry their world (`fedora45--…src.rpm`,
  `alpine3.24--<origin>-<pkgver>-r<pkgrel>-<commit12>.src.tar`, `rocky10.2--…src.rpm`, `rust--rustc-<ver>-src.tar.xz`,
  `kernel--linux-<ver>.tar.xz`, `build--levitate-build-<commit12>.tar`, `recipe--…`, `git--…`). A file over 2 GiB is
  split into `.part-NN` assets. The repository's content is kept in `docs/sources-repo/`.
- **Retention.** A bucket is never deleted; it is kept while any release that references it is offered for download,
  and for at least three years after that release was last offered. The offer uses the same words.
- **What is collected.** One file per `SOURCES.txt` row, each the complete source of that row: the Fedora source RPM
  of every locked RPM (signature checked; an unsigned Koji copy is accepted after the NEVR check and recorded as
  `"signature": "none"`), one deterministic `.src.tar` per Alpine origin (the aports folder at the commit its
  `.PKGINFO` names plus every distfile its APKBUILD lists, checked against the APKBUILD's SHA-512;
  `os-recipes/aports-source-list.rhai` evaluates the APKBUILD with no network; a distfile whose published tarball
  was regenerated (the same unpacked tree, other bytes) is accepted only through a dated exception naming the exact
  file and both SHA-512s, recorded in `sources.json` and noted in `SOURCES.txt`), the kernel tarball, the busybox and
  musl tarballs of the initramfs busybox, the Rocky source RPMs and Rust source of Recipe's runtime images, the
  source of the Bun runtime the terminal apps' binary links (Bun at its pinned tag; the oven-sh/WebKit commit Bun
  pins; every static dependency Bun pins in `scripts/build/deps/*.ts`; the ICU release named in WebKit's
  Dockerfiles; the crates.io crates of Bun's `Cargo.lock`), the recipes' pinned sources, and one `levitate-build-<commit12>.tar` per release (os-recipes, variants, LICENSES and the
  recipes submodule at the release's commits: every build script and configuration). The project's own repositories
  are not listed.
- **When.** Every build collects into the builder store (`.artifacts/store/sha256`) after the preseeds, before the
  system part; files already there are not fetched again. `cargo xtask release sources <distro> --plan` lists what a
  collection would fetch. `--no-sources` skips the step for a quick local build; such a build cannot be published.
  A file no source serves stops the build with one line per entry and the way forward (relock, `cargo xtask release
  sources --add FILE`, or `--no-sources`).
- **SOURCES.txt.** Written next to the ISO from the collection (`sources.json` beside it). Its header is the offer:
  the source is published in the store while the release is offered and for at least three years after; for the same
  period it is also provided on request to the issue tracker at the cost of distribution. It names the superproject
  and recipes commits. Columns, tab separated: name, version, licence, upstream URL, SHA-256 of the mirrored file,
  mirror URL, binary packages. Each mirror URL is fixed at build time (the store's URL when `index.tsv` already holds
  the file, else the planned bucket of this release), so the signed manifest's hash of `SOURCES.txt` is final.
- **Publishing.** `release publish` checks the collection first (complete, licences complete, every file present),
  uploads what this build's `SOURCES.txt` names to the bucket it names after the token step, pushes `index.tsv`, and
  HEAD-checks every mirror URL before moving the channel. It refuses an incomplete build; `--promote-without-sources
  "<reason>"` publishes anyway and writes the reason into the release body and the signed manifest (`source_gap`).
  `cargo xtask release sources <distro>` does the upload alone; `cargo xtask release sources-check <os> <serial>`
  HEAD-checks a published release, and the store's weekly workflow runs it for every release on a channel.
- **1.0.** Its `SOURCES.txt` predates the store. `release sources <distro> --backfill 1 --commit <commit>` mirrors
  its rows into `bucket-<os>-1`. The 1.0 manifests have no `source` block, so `--commit` names the commit they were
  built from; the release runbook gives it and the evidence. The variant, the runtime-image manifests and the
  tools' notice are read from a worktree of that commit. It adds the unsigned assets `SOURCES-MIRROR.txt` and `THIRD-PARTY-LICENSES.txt` (the notice of the
  1.0 tools) to `<os>-1`; the signed files are not touched. 1.0's initramfs runs busybox.net's prebuilt busybox
  1.35.0, whose build configuration is not held, so once 1.1 is on `stable` the 1.0 ISO and `boot.tar.zst` are
  withdrawn (`cargo xtask release withdraw <os> 1 --assets iso,boot`; release runbook, step 11).
- **Busybox.** `os-recipes/busybox-static.rhai` builds busybox 1.38.0 against musl 1.2.6 (with the pinned patch
  files of `os-recipes/busybox/musl-patches/`) from source in the Rocky
  kernel-deps root with the committed `os-recipes/busybox/config`, reproducibly; the init applets are checked, other
  drops are written in `busybox/applets.expected`. The `busybox-reproducible` scenario builds it twice and once from
  the release's mirrored sources alone.
- **Licence files in the image.** `/usr/share/doc/levitate/LICENSES.txt` carries the offer. LevitateOS's packages
  carry their own `%license` files. AcornOS takes each package's licence files from its source bundle into
  `/usr/share/licenses/<origin>/<distfile-stem>/` (linux-firmware's `WHENCE` and `LICENCE.*` included), the generic
  texts into `/usr/share/licenses/common/<id>/LICENSE`, and lists every installed package with its folder or override
  reason in `/usr/share/licenses/INDEX.txt`. An origin that yields no file needs `paths` or `none` in
  `distro/variants/acorn/licence-files.toml`, or the build stops; `LEVITATE_LICENCE_GAPS=allow` builds anyway, marks
  the gaps in `INDEX.txt` and the build cannot be published without `--promote-without-sources`.
- **Licence files of the RPM systems (checked 2026-12-14, rechecked on 10.3 the same day).** EmberOS needs no `licence-files.toml`: the builder reads that file only in the APK path (`licence_files.rs`, `apk()`); for an RPM variant `harvest` adds nothing and records `complete: true`, so LevitateOS and EmberOS are treated the same, and an override file would have no effect. What the RPM path does not check is that each package has a licence file: `check licences` only tests that the `%license` files the rpmdb names exist in the tree, and that there is at least one. Against the Rocky 10.3 `filelists` of EmberOS's two locks (202 packages from 140 source packages; rechecked on 2026-12-14 after the move from 10.2, same counts and the same nine), 53 packages have no file under `/usr/share/licenses`, and for 36 of them a sibling package of the same source package in the lock carries it (for example `coreutils-common`). Fourteen source packages have no licence file under `/usr/share/licenses` in any locked package. Five of them keep one elsewhere: `firewalld` (`/usr/share/doc/firewalld/COPYING`), `libndp`, `libnftnl` (`/usr/share/doc/<name>/COPYING`), `microcode_ctl` (`/usr/share/doc/microcode_ctl/LICENSE.intel-ucode`) and `python3`/`python3-libs` (`/usr/lib64/python3.12/LICENSE.txt`). Nine ship none: `libacl`, `libattr`, `libbpf`, `sqlite-libs`, `xfsprogs`, `zlib-ng-compat`, and the data or layout packages `basesystem`, `filesystem` and `ca-certificates`. The source RPMs of all of them are in the source store, so the source offer is complete; the image itself carries no licence text for those nine. The Fedora 45 locks of LevitateOS were not run through this check. Whether the six libraries and tools need a text added is the owner's call; if so, the way is a harvest step for RPM variants (and a `check licences` line that every locked package or its source package has a licence file), not a `licence-files.toml`.
- **Notices of the project's programs.** Every program the project compiles carries `THIRD-PARTY-LICENSES.txt`
  (`distro/builder/src/notices.rs`: each linked crate or npm package, Rust's standard library and, for static
  programs, musl or the Bun runtime, with its licence files verbatim), written into the prepared source so it is part
  of every prebuilt key. The base of both OSes carries `/usr/share/licenses/levitate-tools/` (the project's licence
  and one notice for every workspace tool, recab and the install tools included) and `/usr/share/licenses/ginux/`
  (Ginux's `LICENSE`, `NOTICE` and notice), installed with recipe's tree, so every update's base carries them. The
  live medium adds `/usr/share/licenses/install-tui/`, the login screen `/usr/share/licenses/reclogin/`. recipe-pm
  installs the same notices under `share/licenses/recipe-pm/` and declares `(MIT OR Apache-2.0) AND Apache-2.0 AND`
  the union of what it links. Recipe's runtime image releases in `LevitateOS/prebuilt` carry a `SOURCES.txt` of their
  Rocky and Rust sources.
- **Check.** `cargo xtask check licences <distro>` reads a release run's system tree (no VM) and checks the above.
- **Known limits** (found in review, 2026-12-07; none is a gap in a complete build's source, each is a place to
  improve):
  - Rocky source RPMs are checked against the one Rocky key committed in
    `distro/builder/os-recipes/sources/RPM-GPG-KEY-Rocky-10`. There is no fallback to Rocky's published key file
    when a vault RPM is signed by another key: such a row fails, and the way forward is to commit that key.
  - Some collection errors name the failed entry and its URLs but give only the general way forward (relock,
    `release sources --add FILE`, `--no-sources`), not the exact file to add.
  - A build from a changed tree (`--allow-dirty`) still writes `SOURCES.txt` with the commits it was built on.
    Those commits do not hold the changes. The signed manifest's `"dirty": true` is the only marker.
  - `.artifacts/sources/collected.tsv`, the local record of what was collected, only grows. Delete it to start the
    record afresh; the store files stay.
  - Own sources are left out by matching their URL against the `https://github.com/LevitateOS/` prefix. A fork or
    a mirror of an own repository under another URL would be listed as third-party source.
  - The third-party notices list MPL-2.0 crates with their licence text. They do not point at each crate's source.
    The crate source is on crates.io at the version the notice names, and it is in the vendored tree of the
    release's build tar.
  - The `SOURCES.txt` of a `recipe-runtime-*` prebuilt release comes from the newest local `sources.json` that
    names the runtime group. A collection made before a runtime-image change gives an older list. Collect again
    before `prebuilt publish-runtime`.
  - Pushing `index.tsv` to `LevitateOS/sources` is not retried. When a push races another, run `release sources`
    again: it skips what is uploaded and adds only the missing index lines.
  - A split file's mirror column holds its part URLs joined by commas. A reader has to join the parts in order
    before checking the SHA-256.
  - The `busybox-reproducible` scenario proves that no source came from the network by reading Recipe's log text
    ("from the offline cache"), not through Recipe's `--no-network` switch, which the builder's `Invocation`
    cannot pass yet.

## 13. The mirror: pinned files stay available

Every download the builder and Recipe make is pinned by SHA-256. The pin keeps the bytes honest, not available: Alpine deletes superseded builds from a branch, Rocky moves a minor release to its vault, Fedora moves a release to the archive. The LevitateOS mirror keeps a copy of every pinned file the project may redistribute. Design: `docs/production-readiness-designs/05-durable-pinned-inputs.md`.

- **Where.** GitHub release assets in the public repository `LevitateOS/mirror`: 256 releases `sha256-00` to `sha256-ff`, one asset per file, named by its SHA-256. A file is at `https://github.com/LevitateOS/mirror/releases/download/sha256-<first two hex digits>/<hex>`. Nothing is ever replaced or deleted.
- **What.** Every file whose digest appears in a builder lock (`distro/builder/os-recipes/sources/*-lock.rhai`) or a group's pins (`recipes/*.pins`, every section), plus the `url` SOURCES of the recipes `distro/mirror.toml` allows (gxx and the free CLI tools). Never codecs, steam, antigravity, muse or the AI tools: their terms or patents do not let the project redistribute them.
- **Who reads it.** Recipe, after the pinned URL failed in a way that means the file moved (offline cache, then URL, then mirror; `tools/recipe/docs/manual.md`, "Mirror"). The builder's recipes use the same `download()`, so builds fall over to it too. `RECIPE_MIRRORS` replaces the built-in mirror; empty turns it off. The bytes are checked against the pin, so the mirror adds no trust.
- **Keeping it complete.** `cargo xtask mirror check [--upstream]` asks for every file (`--upstream` also reports the pinned URLs that are gone); `cargo xtask mirror sync` uploads what is missing, from the builder store, then upstream, then the parts of the published releases, with `gh` and a token that may write the releases of `LevitateOS/mirror`; `cargo xtask mirror fetch --repo <worktree>` fills a worktree's builder store from the mirror, so an old release builds after its upstream URLs are gone. `base lock`, `base groups` and `base kernel-deps` end by saying how many new files the mirror lacks.
- **The publish gate.** `release publish` refuses while the mirror lacks a file the tree being released pins, and says to run `cargo xtask mirror sync`. `--skip-mirror-check` publishes anyway, with a warning that users may later be unable to reinstall groups.
- **The daily check.** `.github/workflows/mirror.yml` runs `cargo xtask mirror check --upstream` every day (never on push). A red run means a pinned file is in neither place: run `mirror sync` locally; a file no source has needs a relock.
- **Signatures of trust-on-first-use pins.** Before a release, next to `mirror check`, run `python3 -I recipes/generators/check-upstream-signatures.py`: it checks the upstream signature chains of the codecs and steam pins (antigravity has none to check).
