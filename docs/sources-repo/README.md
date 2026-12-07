# LevitateOS sources

This repository holds the complete corresponding source of every program in the LevitateOS and AcornOS releases. Each release's `SOURCES.txt` (an asset of its GitHub release in https://github.com/LevitateOS/releases) lists every source package with its licence, its upstream URL, the SHA-256 of the mirrored file and the URL of that file here. The project's own programs are not mirrored here: their source is https://github.com/LevitateOS/LevitateOS and the repositories it names.

The files are GitHub release assets, not git content. The git content is this README and `index.tsv`.

## Layout

- **Buckets.** Each file is an asset of a "bucket" release. A bucket is named after the release that first needed its files: `bucket-<os>-<serial>` (for example `bucket-acornos-2`), then `bucket-<os>-<serial>-2`, `-3` and so on once a bucket holds 900 assets.
- **Download URL.** `https://github.com/LevitateOS/sources/releases/download/<bucket>/<asset>`.
- **Asset names** carry the world the source comes from, so names cannot collide:
  - `fedora45--<name>-<version>-<release>.src.rpm`: a Fedora source RPM (LevitateOS).
  - `alpine3.24--<origin>-<pkgver>-r<pkgrel>-<commit12>.src.tar`: an Alpine origin (AcornOS), with the first 12 hex digits of the aports commit it was built from. The tar holds the aports folder at the commit the package was built from (APKBUILD, patches, init files), every remote file its `source=` names, under `<origin>/`, and a `SOURCE-INFO` file with the aports commit, the repository folder and the URLs.
  - `rocky10.2--<name>-<version>-<release>.src.rpm`: a Rocky Linux source RPM of the programs in Recipe's runtime images.
  - `rust--rustc-<version>-src.tar.xz`: the Rust source of the runtime images' toolchain.
  - `kernel--linux-<version>.tar.xz`: the kernel.org tarball.
  - `build--levitate-build-<commit12>.tar`: the build scripts of a release (`distro/builder/os-recipes`, `distro/variants`, `LICENSES`, and the `recipes/` submodule at its pinned commit). With the kernel tarball and the kconfig in it, it is the kernel's complete source; the same holds for busybox.
  - `recipe--<recipe>-<key>-<version>.<ext>`: a file a recipe pins by URL, as it was downloaded.
  - `git--<repo-name>-<commit12>.tar`: `git archive` of a commit a recipe pins.
- **Split files.** A file over 2 GiB is stored as parts of 2000000000 bytes, `<asset>.part-01`, `<asset>.part-02` and so on. Join them in order (`cat <asset>.part-* > <asset>`) and check the SHA-256 of the whole.
- **Never replaced.** An asset that `index.tsv` lists is never replaced or deleted. If a later build needs a different file under a name a bucket already uses, it plans the next free name, `<asset>.2`, `<asset>.3` and so on, and `index.tsv` records that name.
- **Same bytes, several buckets.** When two releases were built before either was published, each release's signed `SOURCES.txt` names its own bucket, and each bucket gets a copy. Later builds that find a file's SHA-256 in `index.tsv` point at the first copy listed.

## index.tsv

One line per stored copy, tab separated, after a header line that starts with `#`:

```
sha256	size	asset	bucket	first-release
```

- `sha256`: the SHA-256 of the whole file.
- `size`: its size in bytes (of the whole file, also for a split one).
- `asset`: the asset name; for a split file, its parts comma-joined.
- `bucket`: the bucket release that holds it.
- `first-release`: the release whose upload added this copy, `<os>-<serial>`.

One SHA-256 may have several lines, one per bucket that holds it. A lookup takes the first line. Only `cargo xtask release sources` (in https://github.com/LevitateOS/LevitateOS) writes this file and the buckets.

## Retention

A bucket is never deleted; it is kept while any release that references it is offered for download, and for at least three years after that release was last offered.

## Checks

The weekly workflow `sources-check` sends a HEAD request for every mirror URL that the source list of each published release names (each release up to the serial of its OS's channel in LevitateOS/releases) and fails when one does not answer 200 with the size `index.tsv` gives. It runs `cargo xtask release sources-check <os> <serial>` from https://github.com/LevitateOS/LevitateOS and needs no secret. A red run means a file is gone or was never uploaded: run `cargo xtask release sources <distro>` (or `--backfill <serial>` for a release built before this store) on the owner's machine.

## Verifying a file

Take the SHA-256 from the release's `SOURCES.txt` (signed through the release's `release.json`) and compare it with the downloaded file. For 1.0, whose `SOURCES.txt` predates this store, the mirror URLs and hashes are in the unsigned `SOURCES-MIRROR.txt` of the same GitHub release.
