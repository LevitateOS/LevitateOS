# Release runbook

The steps of every OS release, once, in order, with the time each takes. Three
kinds of release use them (docs/production-readiness-designs/03-security-update-process.md,
"Cadence"):

- **Monthly**: all three OSes in the same week, with a full relock, regenerated
  group pins, a kernel bump within the line and every fix merged since the last
  release.
- **Out-of-band**: the same steps, started when an upstream fix cannot wait for
  the month (a known-exploited or critical flaw, or an end of life). Target: 7
  days from the start to the published channel.
- **Base move**: a planned release that moves an OS to the next upstream branch
  (AcornOS from Alpine v3.24 to v3.25, EmberOS to the next Rocky Linux 10
  minor, LevitateOS to the next Fedora). Never combined with an out-of-band
  release. It has the extra steps marked **(base move)**.

`cargo xtask release prepare` will do steps 1 to 6 in one resumable command;
until it exists, they are done by hand as written here.

Times are for this build host (KVM). A step marked *not measured* has not run
in its current form yet; write the time here after its first run.

## 1. Version and notes

Edit `distro/variants/<distro>/distro.toml`, `[identity]`:

- `release_serial`: one more than the published serial (`cargo xtask release
  status <os>` prints it). Systems compare serials only.
- `os_version`: the next minor version (1.0 to 1.1); `2.0` for a base move
  when the owner says so.
- `release_notes`: the notes page of that version,
  `https://levitateos.org/releases/<os>/<version>`.

Write the notes file `docs/website/src/releases/<os>-<version>.json`: what
changed, as facts (package, old and new version, CVE identifiers), and the
limits by id (`limits.json` holds their text). Step 8 writes `tested` and
`tested_source`; `(cd docs/website && bun run check:truth)` fails while `tested`
is empty, so write the file when the release's runs exist, or record them in
the same commit.

Due in the notes of the first LevitateOS and the first EmberOS release that has
sudo-rs as its sudo (delete this paragraph after both): "Before you update, keep
a root shell open, and run `visudo -c` after the update: sudo is now sudo-rs,
which skips rules of kinds it does not support." Link the list of those kinds, the
docs page "Variants", part "sudo".

Due in the notes of the first LevitateOS, EmberOS and AcornOS release that has
recfirewall (delete this paragraph after the three):

- New: "recfirewall replaces firewalld. One file, `/etc/recfirewall.toml`, says what may
  reach this computer, from where and why; everything else is refused, as before. Your
  agent sees, opens, closes and checks ports with the tools `firewall_state`,
  `firewall_change` and `firewall_check`; you use the command `recfirewall` or the
  Firewall page. SSH stays open to everyone when you turn it on. A small service holds the
  rules, so that no other program can change or wipe them." On a desktop: "Plasma's
  firewall page" (LevitateOS) or "firewall-config" (AcornOS) "is gone with firewalld."
- Updating: "The settings of all firewalld zones in use, rich rules included, are taken over
  at the first start of the new release. A port opens only for those who got in on every
  network; SSH stays open. `sudo recfirewall state` lists what was not taken over, such as
  port forwards and rules with a limit."
- Updating: "If you had turned firewalld off, the new firewall is on after the update."
- Updating, one root: "The new firewall starts with the restart that ends the update. Until
  then firewalld goes on with its old rules; do not restart it by itself, because its files
  are gone already."
- Updating, two roots: "The older root still has firewalld, with its own old settings. Ports
  you open or close in the new release are not opened or closed there."

Due in the notes of the first LevitateOS release whose Plasma group starts KDE Wallet for
`org.freedesktop.secrets` (delete this paragraph after it):

- Fixed: "Programs can save sign-ins in KDE Wallet after an automatic login too. Before, they
  failed with 'The name is not activatable'. After an automatic login KDE Wallet asks for its
  password the first time a program needs it; after a login with your password it is open.
  Over SSH, programs reach the wallet while you are also logged in to the desktop."
- Updating: "If you signed in to a program while this was broken, it may have saved your
  sign-in unencrypted. Sign in to it again, for example with `cf auth login --use-keyring`."

Due in the notes of the first LevitateOS and the first EmberOS release whose core utilities are
only the Rust ones (`docs/requested.toml`, `rust-coreutils-only`; delete this paragraph after
the two):

- Changed: "The core utilities are the Rust ones alone. `/usr/lib/gnu-coreutils` is gone, and so
  are `chcon` and `runcon`."
- Updating: "`mv` is the Rust one too. Files it moves to another disk or partition get the time of
  the move, and programs inside a moved folder lose their set-user-ID bit. To keep both, use
  `cp -a` and remove the original. Remove `/usr/lib/gnu-coreutils/bin` from your `PATH` if you
  added it."

Time: minutes.

## 2. Base move only: the new branch **(base move)**

- AcornOS: in `[sources.rootfs_source.base]`, set `release` to the new branch
  (`"v3.25"`) and `signing_key` to the key that branch's `APKINDEX.tar.gz` is
  signed with (its `.SIGN.RSA.<key>` member names it; v3.25 is signed with the
  same key as v3.24).
- LevitateOS: the same fields for its base distribution (Fedora number and key).
- EmberOS: the same fields for Rocky Linux (minor release like `"10.3"` and
  the `keys/RPM-GPG-KEY-Rocky-10` key). It is on 10.3. `cargo xtask base lock` takes a release from the
  vault when the vault has it and from `pub/rocky/<release>` until then, and prints which; the
  pinned files must be in the mirror (`cargo xtask mirror`) before a lock on
  `pub` is released (docs/support-policy.md, EmberOS section).

Time: minutes.

## 3. Relock

The image build of section 6 does this section by itself. Run it by hand after a base move, or
to see what changes before the build (`cargo xtask build release <distro> --plan` only reads).

```sh
cargo xtask base lock <distro>      # base, desktop and apps-build locks
cargo xtask base groups <distro>    # the release groups' pins
cargo xtask mirror check --upstream
```

Every lock is rewritten in full; nothing is kept from the last release.
The packages' install scripts never run, so `base lock` stops, writing no
lock, when a base or desktop package has a script that is new or changed, or
when an entry of `distro/package-scripts/<distro>.toml` has nothing to answer.
It names each one and writes its text to
`.artifacts/package-scripts/<distro>/`. Read it, do in the effect recipes what
it needs, write `done`, `not_needed` or `missing` in the ledger with the
printed `scripts = "…"` line, and run the command again. `cargo xtask base
scripts <distro>` does the same check on the committed locks without moving
them.
`mirror check --upstream` asks the mirror for every pinned file and reports
the pins upstream no longer serves: run `cargo xtask mirror sync` until the
mirror has them all, or a user's reinstall of that group fails.

Computers with the last release read the public recipes too, through
`recipes/index.json`, and their base is the old one. `base groups` takes a
package out of its group when the new base has it, and moves it when another
group needs it. On the last release it is then missing: on 1.3 this stopped gpg,
KDE Wallet, FFmpeg and firewalld (2026-12-28). So `index.json` stays at the
commit it names until the new release is out (section 10): recipes are fetched
at that commit, so nothing pushed after it reaches those computers, and the
image build takes the recipes of its own commit. The build never writes
`index.json`; do not run `recipe index` in between either.

A recipe has to change for the last release meanwhile? Then compare first:
every package that left a group since the commit `index.json` names, and is not
in the last release's base, must be in that group's pins before `recipe index`
is run. For 1.3 these are `libgcrypt` and `libgpg-error` (desktop-libs),
`hwinfo-libs`, `libx86emu` and `ntfs-3g-libs` (filesystems).

Time: *not measured*.

## 4. Kernel

When a newer kernel of the line exists, pin it in
`distro/variants/<distro>/kernel/metadata.rhai` and publish it:

```sh
cargo xtask kernel publish <distro> --upload
```

It compiles for a long time and resumes where it stopped (the `[fail]` line
says which step, `--from STEP` starts there). Time: *not measured*.

Publishing refuses a staged private key, and after a successful upload deletes
the build's module signing key (`build/certs/signing_key.pem`), so nobody can
sign another module for that kernel. Packaging the same build again then
needs `--from config`, which builds it again.

## 5. Prebuilts linked against the base **(base move)**

A base move changes the libraries the prebuilts link against. The ones a recipe
pins (`rec-apps`, `login-screen`, `recsecret`, `xlibre`, `firewall`, `web-console`) are
compiled, published and pinned by the image build of section 6. The others are
compiled by the build when their published key is not the current one. To do one
by hand:

```sh
cargo xtask prebuilt list        # one `<family> <name> [--distro <id>]` per line
cargo xtask prebuilt build <family> <name> --distro <distro>
cargo xtask prebuilt publish <family> <name> --distro <distro>
```

for every line of the distro whose family is `display-server`,
`login-screen` or `desktop-apps`. EmberOS is headless and has none of these
families: this step is a no-op for `ember` (its server groups need no
base-linked prebuilts).
EmberOS's `core-utilities` prebuilt is compiled in the compiler
image, not against the base lock: build and publish it again after a new
uutils pin, compiler image or notice (distro/builder/README.md, "Core
utilities").

`desktop-apps` also gives every system's base the Recab app's and the
Updater's programs (`distro/builder/src/base_apps.rs`). Time: *not
measured*; the XLibre display server alone compiles in about 20 minutes.

## 6. Build

```sh
cargo xtask build release <distro>
```

Commit and push first: the build refuses otherwise. On the development computer it
then makes everything the newest, and builds on the build machine (`--plan` shows it
all and changes nothing):

1. It asks for newer packages, newer programs in every recipe of the system, and our
   prebuilts of the system whose key changed (not another system's). What it cannot find out or move is named, and stops it.
2. It writes the locks and the recipes' pins, tries each recipe whose program moved, and commits
   and pushes them (`distro/builder`, `recipes`, then their pointers). When somebody else pushed
   meanwhile it stops and says where the commit is.
3. Prebuilts of ours are compiled on the build machine (job `prebuilts`), fetched, published
   from here and pinned.
4. The build machine takes that commit and builds, as job `build-release-<distro>`, which goes on
   when the connection ends. The end of the output names the result and the command that gets it.

`--here` builds on this computer. After a failure the same command tries the same commit
again with the same packages for 12 hours. The machine needs the distro's kernel.
Make no commit in this checkout while it builds (the system part discards a
build whose sources changed under it); use a worktree.

The build collects the release's source into the builder store first
(`.artifacts/store/sha256`) and writes `SOURCES.txt` and `sources.json` next
to the ISO. Never publish a build made with `--no-sources`: `release publish`
refuses it. A licence gap on AcornOS stops the build with the origins to add to
`distro/variants/acorn/licence-files.toml`. Then check the built tree:

```sh
cargo xtask check licences <distro>
```

Time: the two desktop release ISOs took about 5 hours together on
2026-11-12, before the build redesign; minutes when only the image steps run
again. The first source collection fetches tens of GB (*not measured*; size it
first with `cargo xtask release sources <distro> --plan`); later builds fetch
only what changed.

## 7. Scenarios

The release level of `testing/gate.toml` is the whole list: the medium starts, a desktop install made
through the install screen starts and lets the person log in, and the published release updates to
the new one, with two roots and with one. The gate of step 8 runs it. Any other scenario runs by name
(`cargo xtask test <scenario> <distro>`) when the part it covers changed; none is needed to publish.

`test update` installs published releases of the OS from their own ISOs,
changes them as a person does (a catalog program, an `/etc/profile` line, a
`/home` file), updates them to this build through a local signed channel with
their own `recab update` or `recupdate apply`, and checks the result: serial,
os-release, kernel, the base's recab, recab-gui and updater-gui by hash and in
Recipe's receipt, the boot default, the person's changes, init health, the
login screen, a refused damaged base and a refused lower serial. Without
`--from-release` it runs from **serial 1** and from the serial the public
channel names (once when they are the same); both are required for a release,
because every 1.0 machine takes its first update with its own 1.0 code. From
serial 1 it does and checks both steps (`docs/release-engineering.md`, section 6):
the base with 1.0's tools, then the groups with this build's. One
from-release alone: `--from-release <os>-<serial>`. The published releases are
downloaded once into `.artifacts/releases-cache/<os>-<serial>/` and checked
against `distro/keys/release/*.pub`.

After a base move, read each run's `after-update.json` line in the evidence:
a catalog program that needs a library the new base lacks is listed there with
the way forward; that is expected, a missing list is not.

Time: *not measured*. `test update` makes one install and one update per
from-release and mode, so it takes about twice the `install` scenario per
from-release.

## 8. Site data and publish

**Held back by the owner, 2026-12-22:** the AcornOS 1.2 build of 2026-12-20 (release run
`A2byugQdm9U27nvU`, source `bfbff66a`) has Firefox 161 without security fixes. Do not publish
it. 1.2 goes out from a build with Firefox ESR (`c436ad66` or later); remove this note then.

```sh
cargo xtask gate run --level release <distro>   # on a clean tree; see 21-testing-and-ci.md
cargo xtask gate check <distro> --dir <release_dir from the gate report>  # refuses while hardware records are missing
cargo xtask release site <distro> --dir <release_dir> [--tested-from FILE]
cargo xtask release publish <distro> --dir <release_dir> --allow-plain-key \
  --allow-missing-hardware "<reason>" --dry-run
cargo xtask release publish <distro> --dir <release_dir> --allow-plain-key \
  --allow-missing-hardware "<reason>"
```

Take `<release_dir>` from the finished release gate report's `release_dir`. While
`testing/verification/hardware/` has no records for the release's required
machines, `gate check` and `release publish` refuse at the hardware step unless
`release publish` gets `--allow-missing-hardware "<reason>"`; the reason must say what
is missing (for the 1.2 serial 3/4 releases: the real-hardware records are
missing and the full release-level gate passed in virtual machines only).
`--allow-missing-hardware` waives only absent hardware records: the release-level
gate report must still be finished and passed, and a hardware record that exists
with a failed, blank or unrecognised line is still refused. The signed
`release.json` records the missing machines and reason under `verification.hardware`.
`--allow-plain-key` is
required while signing uses the plain key file `~/.config/levitate/release.key`
(docs/release-keys.md). Pass the same `--dir` to `release site` and both publish
runs, and run them from the same checkout: `release site` writes the notes and
`releases.json` in that checkout's repository root, and `release publish` reads
the notes from its own checkout.

`release site` writes `tested` and `tested_source` into
`docs/website/src/releases/<os>-<version>.json` from the release build's
scenario run manifests: a successful run counts when its `inputs` lead back to
that build by run id, directly or through another successful run. It also
replaces the distro's entry in `docs/website/src/data/releases.json`, which
step 9 deploys, and leaves the rest of each file alone. It needs only the build
folder, so it runs before `publish`: the release body and `check:truth` need
`tested`. Without `--dir` it takes the newest release folder, which is not that
one if another build landed meanwhile, and reads the runs from this checkout's
`.artifacts/out/<distro>`. With `--dir` it reads them from that folder's own
tree, `<checkout>/.artifacts/out/<distro>/scenarios/`, so the runs of a build
made in a worktree are found where that worktree made them. When no run leads
back to the build it refuses as well: run the scenarios (`cargo xtask test all
<distro>`), or pass `--tested-from FILE` with a list you checked by hand, which
it records with `"tested_source": "hand-checked"`. Do not reuse the previous
serial's `tested` list. Commit and push the generated `docs/website` files and
the superproject pointer before step 9 deploys them.

Publish's first step, `gate`, publishes only what the local gate passed. Without
`--dir` it takes the newest release-level gate report that ran the distro
(under `~/.local/state/levitate-gate/reports/`) and publishes that report's
release folder after checking the ISO's sha256 again; with `--dir` the ISO must
be one a release-level report built or reused. The report must be finished, not
cut for the distro, from a clean tree, with every step and product passed and
exactly the release level's cells of `testing/gate.toml`, each pass or cached.
Its commit must be `release.json`'s `source.commit`, or a later one that
differs from it only in test code: the gate then reused the product instead of
building it again, and `cargo xtask gate --help` has the rule, which publish
works out again from git. Its kind sets the
hardware records needed in `testing/verification/hardware/<os>-<version>/`
(every required machine for `full`, one with the "Boot and login" lines for
`relock`; `cargo xtask gate record-hardware`). The step prints the report id,
commit and date, refuses while a gate run is going on, and writes
`verification` {gate, kind, report, commit} into the signed `release.json`
(`commit` is what the release was built from; a `tested_commit` follows when
the report checked a later one).
`--allow-missing-hardware "<reason>"` waives only missing hardware records and
writes `verification.hardware` {records: "missing", reason, machines}; the gate
report must still pass, and failed or incomplete hardware records still refuse.
With `--prepare` and `--signatures` give it, and the same `--dir`, to both runs.

Every file it uploads must be, byte for byte, the one the gate report recorded
for the release product, and the tag `<os>-<serial>` must be free or already
name the release's commit; both are checked before anything is sent.

Publish also makes the signed list of program updates of the system
(`docs/release-engineering.md`, sections 4 and 10). The release folder must hold the
archives of our own programs in `programs/`, as the release's recipes name them. It refuses a
program that is older than an update systems already have, signs `programs.json` as the third file
beside `release.json` and `stable.json`, uploads the archives to `LevitateOS/prebuilt` and the mirror,
and pushes the list with the channel in one push. The uploads to `LevitateOS/prebuilt` use your
everyday `gh` login.

It signs (the offline key, through the installed signer), checks, uploads and
updates the channel; each step prints `[ok]` or `[fail]`. Assets go into a draft
release, which is made public only after they are checked, as the last step
before the channel. A release that is already public while the channel does not
show it (a publish stopped at the channel step) is refused until you pass
`--resume`. Its `trust path`
step runs after signing and before any upload: `release.json` and the channel
file `stable.json` must verify against the keys the bases of serial 1 and of
the current channel serial carry (serial 1's systems read only a one-line
signature file), or those systems would refuse the update, and the publish
stops there. It downloads those two published bases once into
`.artifacts/releases-cache/`. `--break-trust-of <serial>` (repeatable) accepts
that one published serial's systems lose the update path (a key withdrawn on
purpose; say so in the notes). When the public channel cannot be read, the
step checks serial 1 only and prints a warning that says so; run `check
trust-path` again once the channel answers. `--dry-run` runs every step up to it.

The same check runs by hand on a signed release folder:

```sh
cargo xtask check trust-path <distro> --dir <the release folder>
```

Its `sources` step refuses a build whose source collection or AcornOS licence
files are incomplete; after the `token` step it uploads every source file the
build's `SOURCES.txt` names to `LevitateOS/sources` and pushes `index.tsv`, and
before the `channel` step it checks every mirror URL. To publish with a known
gap, pass `--promote-without-sources "<reason>"` (to `--prepare` and
`--signatures` alike): the reason goes into the release body and the signed
manifest, and the release notes must say so. The upload alone, resumable:

```sh
cargo xtask release sources <distro>
cargo xtask release sources-check <os> <serial>   # HEAD-checks a published release's list
```

The publish token must be able to write the releases and contents of both
`LevitateOS/releases` and `LevitateOS/sources`.

With the offline machine, use `--prepare DIR` and `--signatures DIR` as
`docs/release-keys.md` says; the trust path runs in the `--signatures` run.

It renders the GitHub release body from the notes file, the text of its limit
ids, the runs `release site` recorded, the ISO's SHA-512 and the notes page, and
creates the draft release with it or edits the body of one that exists, so a rerun
refreshes it. `--notes-file FILE` names another notes file (its os and version
must be this release's). It refuses while private vulnerability reporting is
off on LevitateOS/LevitateOS (turn it on with `gh api -X PUT
repos/LevitateOS/LevitateOS/private-vulnerability-reporting`) or
`docs/website/public/.well-known/security.txt` has no `Contact` line or expires
within 30 days; `--no-security-contact-check "<reason>"` publishes anyway and
writes the reason into the body.

To replace the body of a release that is already published, with no build, no
signature and no upload:

```sh
cargo xtask release publish <distro> --notes-only --serial <serial> \
  [--notes-file FILE] [--dir DIR] [--dry-run]
```

It takes the ISO's SHA-512 from the release folder `--dir` names, else from
`docs/website/src/data/releases.json` while that holds this version, and the
release from `--serial` (default: the channel's serial). It always reads that
release's own `release.json`: the notes file defaults to the version it names
(the variant's version is the next release and differs during a cycle), the
notes' version must match it, and `--dir` must hold that version's release
folder.

Time: signing a few minutes; uploads depend on the line (the ISO is about 1.3
to 1.7 GiB plus the parts).

## 9. Website deploy

From the checkout used in step 8, commit and push the `docs/website` changes
(notes, `tested` runs, `releases.json`) and the superproject pointer, then
check and deploy:

```sh
(cd docs/website && bun run check && bun run deploy)
```

`bun run check` runs `check:truth`, the type checks and the build; `bun run
deploy` builds and uploads the site with Wrangler. Step 8 already wrote the
release's entry in `docs/website/src/data/releases.json` and its `tested` runs;
the notes page from step 1 goes live with it. After deploying, check the live
download page, notes page and `releases.json` show the new serial, its
`<os>-<serial>` download URL, and the new ISO's SHA-512 and size. Time: minutes.

## 10. Afterwards

- Give the new recipes to installed systems: in `recipes/`, `recipe index`, commit and push
  `index.json`, then the superproject pointer. Until then they read the recipes of the commit
  before this release (section 3). Computers that have not updated yet read the new ones from then
  on, so first compare as section 3 says.
- Right after publishing, before the website deploy is announced: `cargo xtask gate run
  --level published <distro>`, which runs `cold-fetch` in both modes. It installs the
  published ISO with every package part fetched from the public servers, the keys the medium
  ships and no override, so a part that is missing, or has a wrong hash, is found by you and
  not by a user. It fails at once, naming the missing channel, when nothing is published for
  the distro. It is not part of the `nightly` or `release` level, which run before
  publishing. It passed for 1.2 serial 3 after the cold-fetch harness fix (`c34964cb`);
  run it after every publish.
- Replace the copy of the release on `ssh infra` in `~/Downloads/<os>-<version>/` with
  the published one: download every asset of the new tag (`levitateos-<serial>` for
  LevitateOS) from GitHub into a fresh folder, verify each file's size against the
  GitHub asset list and the signed manifest and the ISO's SHA-512 against the
  published website data, then swap it into place. Change nothing else on infra, and
  record what was checked.
- `cargo xtask release status all` must show all channels fresh.
- The channel file and the list of program updates last 45 days each; a month without a release
  needs `release refresh` before then, which renews both.

### Firefox between two releases

Mozilla ships about every two weeks. When Fedora or Alpine has a newer signed build, put it into the
list of program updates of the release that is published now, with no image build:

```sh
cargo xtask release app-update <distro> firefox --notes <advisory URL> --dry-run
cargo xtask release app-update <distro> firefox --notes <advisory URL>
```

Our own programs go the same way, each by itself: `cargo xtask release app-update <distro> NAME
--from-serial N --dry-run`, then without `--dry-run`. Raise the program's version and commit it
first. For the apps and the groups (`recab-gui`, `updater-gui`, `rec-apps`, `web-console`,
`login-screen`, `recsecret`, `firewall`) build and publish the prebuilt first; the command makes the archive of the
other programs itself. The names and what an update may bring: `docs/release-engineering.md`, section 8,
items 8 and 9. The first list comes with `release publish`; before it, the command refuses.

A program that others need goes first (`UPDATE-NEEDS`); the refusal names it. An update of `recipe` with
another Ginux needs `--ginux-tried-on N`: first run one recipe that starts a program inside Ginux on an
installed system of release N, the oldest the update is for.

`RELEASE_TRY_DIR=DIR` tries any release command on a folder in place of GitHub, with a key made for it;
`cargo xtask release --help` says what the folder holds.

LevitateOS takes the newest build of the Fedora updates repository, AcornOS `firefox-esr` from Alpine's
community repository (the app update and the recipe keep the name `firefox`). The package comes from the
published release's pins: a release that pins Alpine's `firefox` stays on it, and only a new release
moves to `firefox-esr` (do not use `--recipe-from-tree` on such a release: this tree's recipe expects
`firefox-esr`). `--package URL` names an exact one, for example a build that is signed at Koji and not in
updates yet (`https://kojipkgs.fedoraproject.org/packages/firefox/.../data/signed/<key>/x86_64/...`);
an unsigned build is refused. The command checks the package's signature, that its install scripts are
the ones we reviewed, and that everything it needs is in the published release (not in today's locks);
when the release lacks something, only a new release can bring that Firefox. It uploads the package to
the mirror, signs and pushes the list and its recipe and reads the list back. Signing on another machine works as for
`publish` (`--prepare`, `--signatures`).

Before publishing, install the update once on a system of that release: the command checks that the
packages fit, not that the browser starts. A bad update cannot be taken back. Publish a newer one, which
gets the next number. A new release must not have an older Firefox than the update systems already
have: relock first, or `release publish` refuses (`--allow-older-apps` goes on). Releases before 1.4
do not read the list.

## 11. Withdraw the 1.0 boot media (once, after 1.1 is on stable)

1.0's initramfs runs busybox.net's prebuilt busybox 1.35.0, whose build
configuration the project does not hold; every new download of the 1.0 ISO or
`boot.tar.zst` hands that binary out again
(docs/production-readiness-designs/04-source-and-licence-compliance.md, D13).
Once `cargo xtask release status <os>` shows serial 2 (1.1) on `stable` for
an OS, run for that OS:

```sh
cargo xtask release withdraw <os> 1 --assets iso,boot --dry-run
cargo xtask release withdraw <os> 1 --assets iso,boot
```

It refuses while the channel still names serial 1. It deletes only the ISO and
`boot.tar.zst` of the GitHub release `<os>-1` and puts a pointer to the newest
release at the top of its body. `release.json`, its signature, `SOURCES.txt`,
`SOURCES-MIRROR.txt`, `THIRD-PARTY-LICENSES.txt`, `base.tar.zst`,
`recipes.tar.zst` and the parts stay, so `recupdate check` still verifies
serial 1 and its source record still holds. Then remove the 1.0 ISO from the
website's download data (`cargo xtask release site <distro>` for 1.1 has
replaced it) and deploy the website. To keep the assets for a reason, run
`cargo xtask release withdraw <os> 1 --assets iso,boot --keep-assets
"<reason>"` instead: nothing is deleted and the reason is written into the
release body. If busybox.net sends the 1.35.0 configuration, mirror it next to
the 1.35.0 tarball (`cargo xtask release sources --add FILE`, then a line in
the `<os>-1` body) and drop the note on the 1.0 release page; the withdrawal
still happens.

Time: minutes.

## The source store: one-time steps

Do these once, before the first release that uses the source store (1.1):

1. Create the public repository and give it its first commit, the content of
   `docs/sources-repo/` (README with the retention rule, the empty
   `index.tsv`, the weekly `sources-check` workflow):

   ```sh
   gh repo create LevitateOS/sources --public \
     --description "Complete corresponding source of LevitateOS and AcornOS releases"
   tmp=$(mktemp -d) && cp -r docs/sources-repo/. "$tmp" && cd "$tmp" \
     && git init -b main && git add -A && git commit -s -m "Source store: README, index, weekly check" \
     && git remote add origin git@github.com:LevitateOS/sources.git && git push -u origin main
   ```

2. Give the publish token (`~/.config/levitate/release-keys/gh-token.age`)
   write access to the contents and releases of `LevitateOS/sources`.

3. Size the first collection, then collect (both read the locks of the
   checkout; the collection fetches tens of GB into `.artifacts/store/sha256`):

   ```sh
   cargo xtask release sources levitate --plan
   cargo xtask release sources acorn --plan
   cargo xtask build release levitate
   cargo xtask build release acorn
   ```

   EmberOS 1.0 is unreleased: its first release runs the same steps with
   `ember` (`release sources ember --plan`, `build release ember`).

4. Backfill 1.0 (D9): mirror the sources of the published 1.0 releases into
   `bucket-<os>-1` and add `SOURCES-MIRROR.txt` and `THIRD-PARTY-LICENSES.txt`
   to `levitateos-1` and `acornos-1` (the signed files are not touched), then
   check every row. The 1.0 `release.json` files have no `source` block, so
   the commit they were built from is given with `--commit`; the backfill
   reads the variant, the runtime-image manifests and the tools from a
   worktree of that commit, not from today's checkout:

   ```sh
   cargo xtask release sources levitate --backfill 1 --commit 05e8e7547ac45a647e67080decfc488fbdd443b6
   cargo xtask release sources acorn --backfill 1 --commit 05e8e7547ac45a647e67080decfc488fbdd443b6
   cargo xtask release sources-check levitateos 1
   cargo xtask release sources-check acornos 1
   ```

   Both 1.0 releases were built from superproject `05e8e754`
   ("Pin builder (linux-prebuilt recipe …)", 2026-11-18 13:45:40 +0100).
   The evidence:
   - The local release folders the owner published from
     (`.artifacts/out/levitate/releases/release/A1dxUUdTNMkuVDDA`,
     `.artifacts/out/acorn/releases/release/A1e8E8G9C6alXhDL`) hold a
     `release.json` byte-identical to the published one of `levitateos-1` and
     `acornos-1`.
   - Their `timeline.jsonl` start times: LevitateOS at 2026-11-18T12:45:54Z
     (13:45:54 +0100), AcornOS at 15:00:18Z (16:00:18 +0100); the ISOs were
     written at 14:08 and 16:22 local.
   - `05e8e754` is the last superproject commit before 13:45:54. The next one,
     `209b8e4b`, came at 17:18, after both builds. So no commit was made while
     either build ran.
   - Both published manifests name `recipes.revision` `b90fc714…`, the
     recipes pointer of `05e8e754` (it first appears in `1da079ff`).
   - `docs/release-readiness.md` at `d440dd53` says the verification build of
     both distros was "pushed `05e8e754`", with only lint-level edits after the
     build.

5. Hand the licensing reviewer (D11) the offer text
   (`distro/builder/src/source_offer.rs`, `OFFER`), one `SOURCES.txt` and one
   AcornOS `/usr/share/licenses/INDEX.txt` from the first 1.1 build.
