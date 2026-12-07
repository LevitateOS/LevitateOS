# Release runbook

The steps of every OS release, once, in order, with the time each takes. Three
kinds of release use them (docs/production-readiness-designs/03-security-update-process.md,
"Cadence"):

- **Monthly**: both OSes in the same week, with a full relock, regenerated
  group pins, a kernel bump within the line and every fix merged since the last
  release.
- **Out-of-band**: the same steps, started when an upstream fix cannot wait for
  the month (a known-exploited or critical flaw, or an end of life). Target: 7
  days from the start to the published channel.
- **Base move**: a planned release that moves an OS to the next upstream branch
  (AcornOS from Alpine v3.24 to v3.25). Never combined with an out-of-band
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

Write the notes stub `docs/website/src/releases/<os>-<version>.ts`: what
changed, as facts (package, old and new version, CVE identifiers).

Time: minutes.

## 2. Base move only: the new branch **(base move)**

- AcornOS: in `[sources.rootfs_source.base]`, set `release` to the new branch
  (`"v3.25"`) and `signing_key` to the key that branch's `APKINDEX.tar.gz` is
  signed with (its `.SIGN.RSA.<key>` member names it; v3.25 is signed with the
  same key as v3.24).
- LevitateOS: the same fields for its base distribution.

Time: minutes.

## 3. Relock

```sh
cargo xtask base lock <distro>      # base, desktop and apps-build locks
cargo xtask base groups <distro>    # the release groups' pins
cargo xtask mirror check --upstream
```

Every lock is rewritten in full; nothing is kept from the last release.
`mirror check --upstream` asks the mirror for every pinned file and reports
the pins upstream no longer serves: run `cargo xtask mirror sync` until the
mirror has them all, or a user's reinstall of that group fails.

Time: *not measured*.

## 4. Kernel

When a newer kernel of the line exists, pin it in
`distro/variants/<distro>/kernel/metadata.rhai` and publish it:

```sh
cargo xtask kernel publish <distro> --upload
```

It compiles for a long time and resumes where it stopped (the `[fail]` line
says which step, `--from STEP` starts there). Time: *not measured*.

## 5. Prebuilts linked against the base **(base move)**

A base move changes the libraries the prebuilts link against. Rebuild and
publish every prebuilt of the distro that links base libraries:

```sh
cargo xtask prebuilt list        # one `<family> <name> [--distro <id>]` per line
cargo xtask prebuilt build <family> <name> --distro <distro>
cargo xtask prebuilt publish <family> <name> --distro <distro>
```

for every line of the distro whose family is `display-server`,
`login-screen` or `desktop-apps`.

`desktop-apps` also gives every system's base the Recab app's and the
Updater's programs (`distro/builder/src/base_apps.rs`). Time: *not
measured*; the XLibre display server alone compiles in about 20 minutes.

## 6. Build

```sh
cargo xtask build release <distro>
```

Commit and push first: the release records the superproject commit, and
`release publish` refuses a dirty or unpushed tree without its overrides.
Make no commit in this checkout while it builds (the system part discards a
build whose sources changed under it); use a worktree.

Time: the two desktop release ISOs took about 5 hours together on
2026-11-12, before the build redesign; minutes when only the image steps run
again.

## 7. Scenarios

```sh
cargo xtask test all <distro> --flavour desktop --mode ab
cargo xtask test all <distro> --flavour desktop --mode mutable
cargo xtask test update <distro> --mode ab
cargo xtask test update <distro> --mode mutable
```

`test update` installs published releases of the OS from their own ISOs,
changes them as a person does (a catalog program, an `/etc/profile` line, a
`/home` file), updates them to this build through a local signed channel with
their own `recab update` or `recupdate apply`, and checks the result: serial,
os-release, kernel, the base's recab, recab-gui and updater-gui by hash and in
Recipe's receipt, the boot default, the person's changes, init health, the
login screen, a refused damaged base and a refused lower serial. Without
`--from-release` it runs from **serial 1** and from the serial the public
channel names (once when they are the same); both are required for a release,
because every 1.0 machine takes its first update with its own 1.0 code. One
from-release alone: `--from-release <os>-<serial>`. The published releases are
downloaded once into `.artifacts/releases-cache/<os>-<serial>/` and checked
against `distro/keys/release/*.pub`.

After a base move, read each run's `after-update.json` line in the evidence:
a catalog program that needs a library the new base lacks is listed there with
the way forward; that is expected, a missing list is not.

Time: *not measured*. `test update` makes one install and one update per
from-release and mode, so it takes about twice the `install` scenario per
from-release.

## 8. Publish

```sh
cargo xtask release publish <distro>
```

It signs (the offline key, through the installed signer), checks, uploads and
updates the channel; each step prints `[ok]` or `[fail]`. Its `trust path`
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

With the offline machine, use `--prepare DIR` and `--signatures DIR` as
`docs/release-keys.md` says; the trust path runs in the `--signatures` run.

Time: signing a few minutes; uploads depend on the line (the ISO is about 1.3
to 1.7 GiB plus the parts).

## 9. Website

```sh
cargo xtask release site <distro>
```

Then deploy the website (docs/website). The notes page from step 1 goes live
with it. Time: minutes.

## 10. Afterwards

- `cargo xtask release status all` must show both channels fresh.
- The channel file lasts 45 days; a month without a release needs `release
  refresh` before then.
