# GPL corresponding source and licence notices

Findings covered: OS-02 (blocker, B5), ACO-02 (blocker, B3), ACO-06 (high), LEV-15 (medium), REC-19 (medium), REC-39 (low)

## Problem

### Source (OS-02, LEV-15, ACO-06)

- The rule is written but not kept. `docs/release-engineering.md:320` says the listed source is mirrored next to each release before it goes to stable. `release publish` has no such step. It uploads the files and then moves `channels/<os>/stable.json` in the same run (`xtask/src/tasks/release.rs:230-231`, `channel()` at `:633-673`). There is no testing channel, so publishing means promoting.
- `SOURCES.txt` is written by `distro/builder/src/source_offer.rs:262-330`. It holds facts only, never files. The SHA-256 column is the constant `unknown` for every Fedora source RPM (`:373`) and every Alpine origin (`:491`). The URLs point at servers the project does not control: Koji (`KOJI`, `:46`, `:372`) and the aports tree on gitlab (`APORTS`, `:47`, `:484`). Only the kernel (`:521-531`) and recipe sources pinned by URL (`:562-563`) carry a real hash. Git sources get `unknown` too (`:564`).
- The legal basis is a written offer alone (`OFFER`, `:39-43`). It is copied into the image as `/usr/share/doc/levitate/LICENSES.txt` (`licenses_text`, `:111-147`; written by `installed-system.rhai:275-287` from the `licenses` input, `pipeline/source.rs:245`). The project holds none of the source the offer promises.
- Busybox: `distro/builder/os-recipes/busybox-static.rhai:5-13` downloads busybox.net's prebuilt `1.35.0-x86_64-linux-musl/busybox` and installs it as it is. No build config exists for it, so the complete corresponding source cannot be given.
- **Correction to the audit:** this busybox is not AcornOS-only. `release::busybox()` (`distro/builder/src/release.rs:338-349`) has no variant switch, and `parts.rs:207-219` feeds it to every variant's initramfs (`recinit`, `tools/recinit/src/busybox.rs:15-49`). Both LevitateOS 1.0 and AcornOS 1.0 boot through it.
- **Gap the audit missed:** both images also ship Recipe's two runtime images, `usr/share/recipe/runtime/compiler.oci.tar` and `minimal.oci.tar` (`distro/builder/os-recipes/install-tools.rhai:161-163`, checked at `:224-225`). They are Rocky Linux 10 OCI layouts (`tools/recipe/bootstrap/product-ci.json`: `rocky_signing_key`, Rocky vault package URLs). They contain GPL and LGPL programs (gcc, glibc, bash, coreutils). They are not plain Rocky installs. The producer takes a Rocky 10.2 rootfs tar (`base` in `tools/recipe/bootstrap/ginux-acquisition-image.json` and `ginux-minimal-image.json`), converts extra RPMs with `rpm2archive` and merges their `usr/` into it (`tools/recipe/bootstrap/README.md:15-20`), and adds the Rust toolchain tarballs. The merged RPMs (gcc, cpp, glibc-devel, make, git-core, xorriso, diffutils, pkgconf and more, `product-ci.json` `sources`) are never registered in the image's rpmdb. The minimal image keeps only a path subset (`keep`), so its rpmdb may be gone too. `recipe_entries` (`source_offer.rs:534-581`) and `lock_packages` (`:334-345`) do not look at them, so `SOURCES.txt` does not list them at all. The standalone `recipe-pm` downloads the same runtime image from `LevitateOS/prebuilt` (`recipe_release.rs:452-461`).
- The kernel has no patches. Its corresponding source is the kernel.org tarball (`kernel/metadata.rhai`) plus the kconfig in `distro/variants/_shared/kconfig` and `distro/variants/<id>/kconfig`, and the build scripts `os-recipes/kernel/make.rhai` and `linux-compile.rhai`. All are in the public repo, but nothing ties them to a release.

### Licence texts on AcornOS (ACO-02)

- `license_texts` (`source_offer.rs:161-233`) reads each locked APK's `.PKGINFO` licence field. It installs only the project's generic `LICENSES/<id>.txt` (21 files) as `usr/share/licenses/<id>/LICENSE`. Every identifier without a text goes into `MISSING.txt` (`:213-220`). No per-package copyright notice is installed, and no linux-firmware `WHENCE` or `LICENCE.*`.
- The audit's corrected count stands: 40 identifiers in `MISSING.txt`, plus 3 header lines.
- LevitateOS is not affected in the same way. Fedora RPMs carry their own `%license` files, and nothing in the builder drops `usr/share/licenses` (no `excludedocs` anywhere in `os-recipes/` or `tools/recipe/src`). `license_texts` returns empty for RPM (`:162-164`).

### Notices for the project's own binaries (REC-19)

- `recipe-pm` tags itself `MIT OR Apache-2.0` (`xtask/src/tasks/recipe_release.rs:20`). The same tag is used in RPM (`:695`), apk (`:777`), README (`:965`), AUR (`:979`), `.SRCINFO` (`:1003-1004`) and Void (`:1028`). But the package also holds the five Ginux tools, which are Apache-2.0 (`tools/ginux/LICENSE`, `NOTICE`). `stage()` copies Recipe's and Ginux's own licence files (`:520-525`). It copies no notice for the crates linked into the static binaries. The deb has no `/usr/share/doc/recipe-pm/copyright`.
- **The same gap is wider than the audit says.** Every install tool in both images is a static musl Rust binary (`os-recipes/tool-crate.rhai:2-19`, `install-tools.rhai`), and so are the TUI and `recipe` itself. The image installs no licence file for any of them and no third-party notice. Ginux's Apache `NOTICE` is not in the image either. `installed-system.rhai:275-287` writes only `LICENSES.txt` and the `license_texts` records. The crate licences are in `deny.toml:5-18`: MIT, BSD, ISC, Unicode-3.0, Zlib, MPL-2.0 and others. Most of them require the notice to go with the binary.
- The tool trees are already vendored ("standalone vendored tree of the tool's crate", `tool-crate.rhai:4`), so every crate's own licence file is on disk when the binary is built.

### Catalog licence records (REC-39)

- `recipes/generators/desktop-runtime-pins.py:297` writes `-` in the licence column of all 111 rows. The pins format has a LICENCE column (`tools/recipe/src/pins.rs:11`), and `cargo xtask base groups` fills it for the group pins (example: `recipes/firefox.pins`).
- **Correction:** the texts are not missing. `desktop-runtime.rhai:33` installs `share/licenses/` with each package's licence texts. Only the metadata in the pins is missing.
- codex, pi and opencode install only the binary (`recipes/codex.rhai:4-6` says so). Recipe fetches these on the user's machine from upstream, and the project does not redistribute them, so this is good practice, not an obligation. `eza.rhai:44-77`, `bat.rhai:40-41` and `jq.rhai:45-46` already show the pattern: a pinned licence source plus a FILES row into `share/licenses/<name>/`. Other non-pins recipes with an open-source licence and no `share/licenses` row: cmake, go, python. Their trees may hold the text already, which has to be checked.

## Constraints and prior decisions

- Recipe is the package manager and Ginux the sandbox. Source fetching and APKBUILD evaluation run through the existing builder and Recipe machinery, not new tools.
- No AI anywhere in this pipeline.
- 1.0 of both OSes is published (2026-11-18), and installed systems exist. Nothing here may change the signed 1.0 assets (`release.json`, its `sources` hash of `SOURCES.txt`).
- `docs/release-readiness.md:7` records the 2026-11-18 decision "written offer plus source manifest". Line 10 already says the same step "keeps what the offer points at". This design finishes that decision. It does not reverse it.
- Gates have an override, and the text names the fact and the way forward.
- CI runs quick checks only. Fetching tens of GB of source, builds and VM runs happen locally (`cargo xtask`).
- AcornOS stays small and musl. The licence files add a few MB at most. No glibc program is added.
- Topic `03-security-update-process` (D9) recommends not holding serial 2 or 1.1 for B3/B5. This design is built so that its parts can land in whatever release is next.
- Topic `06-repo-licences-and-trademark` covers the licence files of desktop-apps, recipes and the apps' Qt notice. It leaves "tools/tui's programs in the image" to REC-19, which is covered here.

## Options considered

1. **Keep the written offer only, fetch source on request.** Rejected. Alpine already deletes old files (ACO-05). The busybox.net binary has no source config at all. GPLv3 §6(b) offers are meant for physical products, and §6(d) needs the project to keep the source reachable itself.
2. **Mirror into `LevitateOS/releases`, as assets of each release.** It is simple, but every release would copy tens of GB, nothing would be shared between releases, and the 1000-assets-per-release cap gets close (697 Fedora sources, 541 Alpine origins, and Alpine origins have several distfiles). Rejected in favour of a content-addressed store with an index.
3. **Paid object storage (R2, S3).** It works, but it needs credentials, a bill and a new service. GitHub releases already serve `LevitateOS/prebuilt` and `LevitateOS/releases` free. Rejected: on 2026-12-07 the owner put both the source store and the pin mirror (05) on GitHub release assets in the LevitateOS org, with no R2 (D1).
4. **Mirror only GPL and LGPL sources.** Rejected. Deciding which licence counts as copyleft for each package is error-prone. MPL and other licences have source rules too. The pin mirror topic (ACO-05/REC-07) wants rebuildability anyway. Mirroring everything costs disk, not judgement.
5. **AcornOS licence files from Alpine `-doc` subpackages.** It is accurate where it works, but Alpine maintainers install licence files only in some APKBUILDs, so coverage is partial and a second source would still be needed. Rejected as the primary path. One mechanism, taking the files from the source bundles that are mirrored anyway, covers every origin, firmware included.
6. **Busybox from Alpine's `busybox-static` apk or Fedora's `busybox` RPM.** The apk would tie LevitateOS to an Alpine lock, and the RPM has a different applet set and glibc. Rejected in favour of one binary built from busybox.net source with a committed config, as today but from source.
7. **`cargo-about` for third-party notices.** It is a good tool, but it adds a tool to the build host and the CI image. The vendored trees and `cargo metadata` already give everything needed. Kept as the alternative in D10.

## Design

### 1. The source store: `LevitateOS/sources`

- A new public GitHub repository, `LevitateOS/sources`. Its git content is a `README.md` and one index file, `index.tsv`. The files are GitHub release assets in "bucket" releases.
- The pin mirror of topic 05 is its neighbour: a separate repository `LevitateOS/mirror` in the same org, also GitHub release assets, with its own digest-named layout (`sha256-<hh>/<hex>`) that Recipe reads without an index. Both are filled from the same local builder store `.artifacts/store/sha256` and uploaded with `gh`. Neither uses R2 or any host outside GitHub.
- Bucket tags: `bucket-<os>-<serial>`, then `bucket-<os>-<serial>-2` and so on when a bucket reaches 900 assets. A file goes into the bucket of the first build that plans it. Later builds that find its SHA-256 in `index.tsv` point at the same URL, so an unchanged source package is normally uploaded once.
- The upload decision is made per planned URL, not per SHA-256 (section 6). When two builds plan the same new file before either is published (both OSes share busybox, musl, the Rocky runtime sources and recipe sources), each signed `SOURCES.txt` names its own bucket, and each publish uploads to that bucket. The bytes are then stored twice. That costs a little disk and keeps every signed URL true.
- Asset names carry their world, so names cannot collide:
  - `fedora45--<n>-<v>-<r>.src.rpm`
  - `alpine3.24--<origin>-<pkgver>-r<pkgrel>.src.tar`
  - `rocky10.2--<n>-<v>-<r>.src.rpm` (runtime images)
  - `kernel--linux-<ver>.tar.xz`
  - `build--levitate-build-<commit12>.tar` (the release's build scripts: os-recipes, variants, recipes)
  - `recipe--<recipe>-<key>-<version>.<ext>` (URL sources, original file)
  - `git--<repo-name>-<commit12>.tar` (git sources, `git archive` of the pinned commit)
- `index.tsv`, one line per stored copy: `sha256  size  asset-name  bucket-tag  first-release`. One SHA-256 may have several lines, one per bucket that holds it. A build that finds a SHA-256 picks its first line. Only `cargo xtask release sources` writes it (commit and push to `LevitateOS/sources`).
- Retention rule (written in the README and in `release-engineering.md` §12, the same words as the offer in section 6): a bucket is never deleted. It is kept while any release that references it is offered for download, and for at least three years after that release was last offered.
- A file over 2 GiB is split into `<asset>.part-NN`, and the row lists all parts. No current source is near that size. The split exists so the step never stops on size.

### 2. Source bundles, one per source package

Every row of `SOURCES.txt` maps to exactly one mirrored file. That file is the complete source for the row.

| World | What is mirrored | How it is fetched and checked |
|---|---|---|
| Fedora (LevitateOS base and desktop locks) | the source RPM named by the binary RPM's `SOURCERPM` (`source_offer.rs:415-432`) | Order: store index, Koji `…/data/signed/<keyid>/src/<srpm>`, `dl.fedoraproject.org/pub/fedora/linux/updates/<ver>/Everything/source/tree/Packages/…`, the Fedora release `source/tree`, and last the unsigned Koji `…/src/<srpm>`. NEVR must equal `SOURCERPM`. A signed copy is checked with `rpmkeys --checksig` against the Fedora key the lock generator already trusts. An unsigned Koji copy (Koji drops old signed copies) is accepted after the NEVR check over HTTPS, and `sources.json` records `"signature": "none"` for it. |
| Alpine (AcornOS base and desktop locks, and the Alpine group pins) | `<origin>-<pkgver>-r<pkgrel>.src.tar`: the aports folder at the commit in `.PKGINFO` (APKBUILD, patches, init files) plus every remote file in its `source=`, under `<origin>/`, and a `SOURCE-INFO` file (aports commit, repository folder, URLs) | aports: a bare cache clone `.artifacts/cache/aports.git`, `git fetch <commit>`, then `git archive`. The commit hash is the trust anchor. `source=` and `sha512sums=` come from evaluating the APKBUILD in Recipe's minimal runtime with no network (new os-recipe `aports-source-list.rhai`). The evaluation sets what abuild sets: `CARCH=x86_64`, `CBUILD=CHOST=CTARGET=x86_64-alpine-linux-musl`, `CTARGET_ARCH=x86_64`, `srcdir`, `pkgdir` and `startdir`, and defines the abuild helpers an APKBUILD may call at top level (`default_doc`, `default_dev`, `amove`, `die`, `msg` and the like) as no-ops. Then `case $CARCH` lists resolve as in the real build. Each distfile is downloaded from its URL, else from `https://distfiles.alpinelinux.org/distfiles/v<release>/<name>`, and checked against the APKBUILD's SHA-512. The tar is deterministic (sorted, mtime 0, uid/gid 0), so its SHA-256 is stable. |
| Kernel | the kernel.org tarball (hash already pinned). Its kconfig and build scripts are in the build tar below. | pinned SHA-256 |
| Busybox (initramfs) | the busybox.net source tarball and the musl tarball, see section 5. Config and recipe are in the build tar below. | pinned SHA-256 |
| Build scripts (one per release) | `levitate-build-<commit12>.tar`: `git archive` of the superproject commit for `distro/builder/os-recipes`, `distro/variants`, `LICENSES`, plus the `recipes/` submodule at its pinned commit | the commits. The tar is deterministic. This covers every recipe that builds a GPL component, kernel and busybox included. |
| Recipe sources (default set, display server, busybox) | the pinned URL file, or `git archive` of the pinned commit | pinned SHA-256, or commit |
| Recipe runtime images (both images, `compiler` and `minimal`) | one Rocky source RPM per binary RPM that went into the image, plus the Rust source | The list comes from the image manifest that `product-ci.json` and `minimal-runtime.json` name (`image_manifest`), not from the finished layout: (1) the `base` Rocky rootfs tar's rpmdb, read with `rpm -qa --qf '%{SOURCERPM}\n' --dbpath` on the pinned tar before any `keep` pruning, run in the minimal runtime; (2) every entry in `rpms`, its `SOURCERPM` read with the existing `rpm_header()`; (3) for `rust` and `rust_components`, the matching `rustc-<ver>-src.tar.xz` from static.rust-lang.org, SHA-256 from its published `.sha256`. Rocky SRPMs are fetched from `dl.rockylinux.org/vault/rocky/<ver>/{BaseOS,AppStream,CRB}/source/tree/Packages/…` and checked against the Rocky key pinned in `product-ci.json`. The minimal image's list is a subset of the base's, so it is listed in full (over-listing is harmless). |

The project's own repositories stay out of the list, as today (`OWN`, `source_offer.rs:51`).

Cross-check: every row of the default-set recipes' `.pins` files has to map to an entry. The desktop lock should be their superset (`cargo xtask base groups` cuts the pins from it). If a row does not map, the step fails and names it.

### 3. When sources are collected, and the new `SOURCES.txt`

- A new builder module, `distro/builder/src/source_mirror.rs`, collects the bundles into the existing content-addressed store `.artifacts/store/sha256/<sha256>` (`rootfs_source.rs:234-236`). Files already there are not fetched again.
- It runs as a step of every build (`cargo xtask build` and `build release`), after the preseeds, because AcornOS licence files come from these bundles (section 4). The first build fetches tens of GB. Later builds fetch only what changed. `--no-sources` skips the step for a quick local build. The image then gets only the generic texts, `sources.json` says `"complete": false`, and `release publish` refuses that build (see below).
- It writes `sources.json` into the run directory: one object per entry with name, version, licences, upstream URLs, SHA-256, size, store path, asset name and mirror URL.
- The mirror URL is known before any upload. It is the first index URL when the SHA-256 is already in `index.tsv`, else the planned `bucket-<os>-<serial>` URL plus the asset name. So `SOURCES.txt` is final at build time and can be hashed into the signed manifest as today (`release.rs:422-430`). `sources.json` marks each entry `planned` or `indexed`, so publish knows what it has to upload.
- New `SOURCES.txt` columns, tab separated: name, version, licence, upstream URL, SHA-256 of the mirrored file, mirror URL, binary packages. The header keeps the offer (section 6), names `https://github.com/LevitateOS/sources`, and gives the superproject commit and the `recipes/` submodule commit the release was built from. `unknown` remains only for a licence that no header states. A missing hash or mirror URL is no longer possible in a complete build.
- On failure the build stops with one line per entry it could not get, for example:
  `alpine busybox 1.37.0-r31: distfile busybox-1.37.0.tar.bz2: upstream 404, Alpine distfiles 404, not in the store. Way forward: re-lock (cargo xtask base apk-lock), add the file to the store by hand (cargo xtask release sources --add FILE), or build with --no-sources (the image cannot be published).`

### 4. AcornOS licence files from the source bundles (ACO-02)

- `license_texts` changes for APK. For each origin it reads the origin's `.src.tar` from the store and takes:
  - files in the APKBUILD folder whose names match `^(COPYING|COPYRIGHT|LICEN[CS]E|NOTICE|WHENCE)([._-].*)?$`;
  - in each distfile archive (tar.*, zip), files that match the same pattern at the archive's top level (under its one root folder), plus every file under a top-level `LICENSES/` folder (REUSE layout).
- They are installed as `usr/share/licenses/<origin>/<distfile-stem>/<file>`. linux-firmware gets its `WHENCE` and every `LICENCE.*`/`LICENSE.*` this way.
- The harvested files no longer travel in the `@@@` record string (`source_offer.rs:221-231`, split in `installed-system.rhai:278`). That string is read with `read_to_string`, so a Latin-1 `COPYING` or a line starting `@@@ ` would stop the build, and linux-firmware's texts would make it many MB. The builder writes them into a folder that is passed as a new `directory` input (`licence_files`), and `installed-system.rhai` copies that folder under `usr/share/licenses/` byte for byte. The record string stays for generated text only (`INDEX.txt`).
- The generic SPDX texts move to `usr/share/licenses/common/<id>/LICENSE` and stay as a reference.
- `usr/share/licenses/INDEX.txt` replaces `MISSING.txt`. One line per installed package: package, origin, declared licence, licence folder, or the override reason.
- Override file `distro/variants/acorn/licence-files.toml`, for origins where the files are deeper or absent:
  ```toml
  [some-origin]
  paths = ["src/doc/COPYRIGHT"]          # paths inside a distfile
  [another-origin]
  none = "public domain; upstream ships no notice (checked 2026-12-xx)"
  ```
- Gate: an origin that yields no file and has no override fails the build. The error lists every such origin with its declared licence and the way forward (add `paths` or `none` to the override file). The gate's own override is `LEVITATE_LICENCE_GAPS=allow`. It still builds, writes the gaps into `INDEX.txt` and marks `sources.json` `"licences_complete": false`. `release publish` refuses that build unless D6's flag is given.
- `licenses_text` (`source_offer.rs:115-126`) is updated to describe the new layout for APK.

### 5. Busybox from source (B5)

- `busybox-static.rhai` is rewritten to build. It keeps its name and its single `busybox` output, so `release.rs:338-349`, `parts.rs` and `xtask kernels publish` (`publish.rs:623`) do not change.
- Sources: `busybox-1.37.0.tar.bz2` and `musl-1.2.5.tar.gz`, both pinned by SHA-256 (the versions are fixed at implementation time to the current stable releases). They are unpacked by Recipe's extract helper, which reads `.tar.bz2` itself (`tools/recipe/src/helpers/build/extract.rs:229,248`). The build root needs no `bzip2` program (its lock has only `bzip2-libs`).
- Committed files in `distro/builder/os-recipes/busybox/`:
  - `config`: the full `.config`. It is upstream `make defconfig` with `CONFIG_STATIC=y` and `CONFIG_TC=n`, and the differences are written in a comment block at the top. `tc` is off because `tc.c` does not compile against kernel headers 6.8 or later (CBQ removed), and the build root has kernel-headers 6.12 (`kernel-deps-lock.rhai:57`). Fixing it with a patch is possible later, but nothing boots through `tc`.
  - `applets.expected`: the applet list of today's 1.35.0 binary (`busybox --list`), with each deliberate drop marked `-<applet>  # reason` (first line: `-tc  # does not build against kernel headers >= 6.8`).
- Build root: the Rocky kernel-deps tools root (`linux-deps.rhai`). The lock already has gcc, make, perl and kernel-headers (`sources/kernel-deps-lock.rhai`). The recipe first builds musl into `WORK/musl` and copies `linux/`, `asm/`, `asm-generic/` and `mtd/` from kernel-headers into its include folder. Then it builds busybox with `CC="WORK/musl/bin/musl-gcc"`, `SOURCE_DATE_EPOCH` and `KBUILD_BUILD_TIMESTAMP` fixed, so the build is reproducible. One binary still serves both variants.
- `verify()` fails if the binary is not static, or if `busybox --list` lacks any of recinit's `INSTALL_INIT_APPLETS` (`tools/recinit/src/install.rs:61`) or `LIVE_INIT_APPLETS` (`tools/recinit/src/tiny.rs:40-43`). Those are the applets that boot. For the rest of `applets.expected` it prints a warning per missing applet that is not marked as a deliberate drop. The warning does not stop the build. The init applets are the gate. Its override is the usual one: edit `applets.expected` with a reason.
- Its source entry (section 2) holds both tarballs, and the release's `levitate-build-<commit12>.tar` holds the config and recipe. Together that is complete corresponding source, scripts included.

### 6. Publishing and the gate (OS-02)

- `cargo xtask release sources <distro> [--dir DIR]`:
  1. reads `sources.json`;
  2. for every entry, checks the exact mirror URL that this build's `SOURCES.txt` names. If that asset is missing from that bucket, it uploads it there, even when the same bytes already sit in another bucket (resumable, like `upload()` at `release.rs:577-631`: same name and size means skip);
  3. adds one `index.tsv` line per new copy and commits it to `LevitateOS/sources`;
  4. checks every mirror URL with a HEAD request for status 200 and the right size.
- `release publish` runs `release sources` as its first step. Before the `channel` step it checks again that every mirror URL in `SOURCES.txt` answers 200 with the right size.
- `release publish` refuses to promote when `sources.json` is incomplete, licences are incomplete, or a mirror URL fails. Message: `SOURCES.txt names 3 sources that are not mirrored: … Run cargo xtask release sources acorn, or pass --promote-without-sources "<reason>"`. With the override, the reason goes into the GitHub release body and the manifest notes (`release.json`, signed), so the gap is public.
- **Withdrawing 1.0's boot media (D13, settled 2026-12-07).** 1.0's initramfs busybox has no config (see "Installed 1.0 systems"). Each new download of the 1.0 ISO or `boot.tar.zst` is a new distribution of that binary. So, once 1.1 (serial 2) of an OS is on `stable`, `cargo xtask release withdraw <os> 1 --assets iso,boot` deletes those two assets from the GitHub release `<os>-1` and puts a pointer to the newest release at the top of its body. `release.json`, its signature, `SOURCES.txt`, `SOURCES-MIRROR.txt`, `base.tar.zst`, `recipes.tar.zst` and the parts stay, so the signature chain and the source record still check. Before deleting, the command reads `channels/<os>/stable.json` and refuses if it still names serial 1. No update path fetches an older release's boot part: `recupdate fetch` downloads the release the channel names (`tools/recab/src/update.rs:5-7`). The override is `--keep-assets "<reason>"` (do nothing, write the reason into the release body).
- `cargo xtask release sources-check <os> <serial>` HEAD-checks a published release's list. A weekly GitHub Actions job in `LevitateOS/sources` runs it for every release in `channels/`. It sends HEAD requests only, so it stays a quick check.
- Offer text, new (`OFFER`, `source_offer.rs:39-43`): "The complete corresponding source of every program in this release is published at https://github.com/LevitateOS/sources, as listed with hashes in SOURCES.txt. It stays there while this release is offered for download and for at least three years after that. In addition, for the same period, we provide it on request …" The rest stays as today. The written offer stays as a second route. The website `/licenses` page (`LicensesPage.astro:29-32`) says the same, and its "Upstream sources are also public" paragraph is replaced by the mirror link.

### 7. Third-party notices for the project's binaries (REC-19)

- New module `distro/builder/src/notices.rs`, also used by xtask.
  - Input: a Cargo workspace (manifest path, its `Cargo.lock`, the vendored folder when present), the binary packages, and the target `x86_64-unknown-linux-musl`.
  - It runs `cargo metadata --offline --filter-platform <target>` and walks only normal dependencies from the given packages. Build dependencies and proc macros are not in the binary.
  - For each crate it takes its licence expression and every file matching `^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT)` in the crate root. If a crate has none, it uses the standard text from `LICENSES/<id>.txt` with a line saying the crate ships no file.
  - Fixed entries: Rust's standard library (from the pinned toolchain's `rust-src`) and musl (`LICENSES/third-party/musl-<ver>-COPYRIGHT`, committed with its version).
  - Output: `THIRD-PARTY-LICENSES.txt` (crate, version, licence, repository, then the texts verbatim) and the SPDX union of all licences.
- In the images:
  - `tool-crate.rhai` writes `bins/THIRD-PARTY-LICENSES.txt` from its vendored tree.
  - `install-tools.rhai` installs `usr/share/licenses/levitate-tools/{LICENSE-MIT,LICENSE-APACHE,THIRD-PARTY-LICENSES.txt}`.
  - For `recipe` it also installs `usr/share/licenses/ginux/{LICENSE,NOTICE,THIRD-PARTY-LICENSES.txt}`, the last generated from `tools/ginux`'s own workspace.
  - The TUI and login-screen prebuilt families do the same. The notice goes into the prebuilt tree, so it travels with the binary and is part of its key.
  - recab and the other install tools are on the live medium only (`ToolLayer::Overlay`, `distro/builder/src/pipeline/live_tools.rs:34-51`). recab reaches an A/B system only through `recsetup --boot ab` at install time, and it is not in `base.tar.zst`. So the `levitate-tools` notice is built once for every workspace tool on the medium, recab included, and installed with the rootfs tools (recipe, recupdate, recguest), which are in base. Then an update's base carries recab's notice even though nothing updates recab itself.
- `recipe-pm` (`recipe_release.rs`):
  - `LICENSE` becomes the computed expression `(MIT OR Apache-2.0) AND Apache-2.0 AND <union>`, used in all seven places listed above.
  - `stage()` adds `share/licenses/recipe-pm/THIRD-PARTY-LICENSES.txt` and `…/ginux/THIRD-PARTY-LICENSES.txt`.
  - The deb gains `usr/share/doc/recipe-pm/copyright` (DEP-5: one paragraph per component, pointing at the licence folder).
- Recipe's runtime image releases in `LevitateOS/prebuilt` (`recipe-runtime-<key>`) get a `SOURCES.txt` asset listing the Rocky SRPMs, with their mirror URLs from section 2.

### 8. Catalog licence records (REC-39)

- `desktop-runtime-pins.py` reads `rpm:license` from the primary index it already parses (it reads `rpm:sourcerpm` at its line ~190) and writes it in place of the second `-` at `:297`.
- codex, pi and opencode each get a `licence` source (the upstream `LICENSE` at the pinned tag, from raw.githubusercontent.com, SHA-256 pinned) and a FILES row to `share/licenses/<name>/LICENSE`, the eza pattern. codex also gets `NOTICE` if upstream has one. cmake, go and python are checked, and fixed the same way where their trees lack the text. Each `PACKAGE.version` is bumped.
- A quick CI check in the recipes repo (`recipes/generators/check-licences.sh`): every recipe without pins whose `ABOUT.license` does not start with `proprietary` must have a FILES row under `share/licenses/<name>/`. Exceptions go in `recipes/generators/licence-exempt.txt`, one recipe per line with a reason. The failure text names the recipe and shows the eza pattern as the fix.

## Changes by component

| File or module | Change |
|---|---|
| `distro/builder/src/source_mirror.rs` (new) | Collect bundles per world into the store. Write `sources.json`. Deterministic tar writer, also for `levitate-build-<commit12>.tar`. APKBUILD list through `aports-source-list.rhai`. Rocky SRPM list from the runtime image manifests (base rpmdb, `rpms` headers, Rust source). Fedora fetch order with unsigned fallback. |
| `distro/builder/os-recipes/aports-source-list.rhai` (new) | Evaluate an APKBUILD in the minimal runtime, no network, print `source` and `sha512sums`. |
| `distro/builder/src/source_offer.rs` | `write()` takes `sources.json`: new columns, mirror URL, no `unknown` hashes, new groups `rocky-runtime-source-packages` and `initramfs-busybox`. New `OFFER` and `licenses_text`. `license_texts` for APK harvests from bundles, writes `common/`, `INDEX.txt`, honours `licence-files.toml`, gate plus override. |
| `distro/variants/acorn/licence-files.toml` (new) | Per-origin paths or `none` reasons. |
| `distro/builder/os-recipes/installed-system.rhai` | New `licence_files` directory input, copied under `usr/share/licenses/`. |
| `distro/builder/os-recipes/busybox-static.rhai` and `busybox/{config,applets.expected}` (new) | Build musl and busybox from source in the linux-deps root. Reproducible. Verify applets. |
| `distro/builder/src/release.rs`, `parts.rs`, pipeline | Run the source step after the preseeds. Add `--no-sources`. Pass the linux-deps tools to the busybox recipe. |
| `distro/builder/src/notices.rs` (new) | Third-party notice generator and SPDX union. |
| `os-recipes/tool-crate.rhai`, `install-tools.rhai`, TUI and login-screen recipes | Generate and install `THIRD-PARTY-LICENSES.txt`, the project's licence files, and Ginux's LICENSE, NOTICE and third-party file. |
| `xtask/src/tasks/release.rs` | New `sources`, `sources-check`, `sources --backfill` and `withdraw` subcommands. Upload per planned URL. `publish` runs `sources` first, checks before `channel`, refuses incomplete builds, adds `--promote-without-sources REASON`. |
| `xtask/src/tasks/recipe_release.rs` | Computed licence expression (lines 20, 695, 777, 965, 979, 1003-1004, 1028). Third-party files in `stage()`. Deb `copyright`. |
| `xtask/src/tasks/prebuilt.rs` (`publish-runtime`) | Add a `SOURCES.txt` asset to `recipe-runtime-*` releases. |
| `recipes/generators/desktop-runtime-pins.py`, `recipes/desktop-runtime.pins` | Licence column filled. Regenerated. |
| `recipes/{codex,pi,opencode}.rhai` (and cmake, go, python if needed) | Licence source and FILES row. Version bump. |
| `recipes/generators/check-licences.sh`, `licence-exempt.txt` (new), recipes CI workflow | Quick check. |
| `LevitateOS/sources` repo (new) | README with the retention rule, `index.tsv`, weekly `sources-check` workflow. |
| `docs/release-engineering.md` §12, `docs/website/.../LicensesPage.astro` | New offer text, mirror link, licence layout, retention rule. |

## Installed 1.0 systems

- **Source for 1.0 itself (both OSes).** Nothing on the machine has to change, because the offer in 1.0's `LICENSES.txt` already points at the serial-1 `SOURCES.txt` URL, and that URL stays.
  - Run `cargo xtask release sources <distro> --backfill 1`. It downloads the published 1.0 `SOURCES.txt`, collects each row from its Koji URL or aports commit (the 1.0 list has both), uploads to `bucket-<os>-1`, and adds an unsigned asset `SOURCES-MIRROR.txt` (same format, with hashes and mirror URLs) to the existing GitHub release `<os>-1`.
  - The signed `release.json` and the original `SOURCES.txt` are not touched.
  - The GitHub release body and the website `/licenses` page get one line pointing at it.
  - Koji keeps old builds, and Alpine keeps distfiles per branch, so the 1.0 sources are still reachable today.
  - The Rocky runtime images in 1.0: their SRPM list is read from the 1.0 base part's layouts (`base.tar.zst`). They are mirrored in the same backfill.
- **Busybox in 1.0.** Both 1.0 initramfs images carry busybox.net's 1.35.0 binary. Its exact config cannot be recovered.
  - Backfill mirrors the busybox 1.35.0 source tarball and says plainly in `SOURCES-MIRROR.txt` and on the 1.0 release page that the build config of that binary is not held.
  - The next release of each OS ships the from-source busybox. It reaches installed systems in `boot.tar.zst`: `recab update` writes the other root's initramfs (`tools/recab/src/update.rs:5-14`), and `recupdate apply` the mutable one (`tools/recupdate/src/boot.rs:31-34`).
  - That release's notes ask 1.0 users to update. Reinstalling is never needed.
  - On A/B systems the update is done by the 1.0 `recab` binary. recab is not in `base.tar.zst` (`usr/bin/recab` comes from the live medium through `recsetup --boot ab`, `live_tools.rs:34-51`), so no update replaces it. That is fine here: 1.0's `recab update` already unpacks the new `boot.tar.zst` into the other root (`tools/recab/src/update.rs:5-14`). Whether 1.0's recab update works end to end is topic `03-security-update-process`. If it does not, A/B users need the manual step that topic names, or a reinstall from a new ISO.
  - Once 1.1 (serial 2) is on `stable`, the 1.0 ISO and `boot.tar.zst` are withdrawn (section 6), so no new copy of the unsourced binary is handed out.
  - The owner has asked busybox.net's maintainer for the config of the published 1.35.0 x86_64-musl binary. If it comes, it is mirrored next to the 1.35.0 tarball and the note on the 1.0 page is removed. The withdrawal still happens (D13).
- **Licence files, third-party notices and Ginux's NOTICE** arrive with the next release's base part (`/usr`) through the same update path. recab's own notice is in base too (section 7). The recab binary on a 1.0 A/B system stays the 1.0 one, so the website `/licenses` page also links the third-party notice generated from the 1.0 tag. On AcornOS that path is not proven yet (topic `03-security-update-process`). Until it is, the mitigation is the website `/licenses` page and the mirrored source, which together carry every notice. ISOs and installs made after the release have the files from the start.
- **Catalog changes (REC-39)** reach installed systems with the next release's recipes archive and when the user updates the recipe. `desktop-runtime`'s texts were already installed.

## Verification

All of this runs locally unless it says CI.

- **New `cargo xtask release sources <distro> --plan`.** It lists every entry, what is already in the store, and the total bytes it would fetch, before downloading anything. Run it first for both distros, to size the store.
- **Build:** `cargo xtask build release levitate` and `… acorn` with the source step on. The build must finish with `sources.json` complete and AcornOS licences complete. Then `grep -c unknown SOURCES.txt` must be 0 outside the licence column.
- **New check `cargo xtask check licences <distro>`**, run on the built rootfs part with no VM:
  - AcornOS: every package in `/lib/apk/db/installed` has its origin folder under `/usr/share/licenses/` or an override line in `INDEX.txt`; linux-firmware has `WHENCE`.
  - Both: `/usr/share/licenses/levitate-tools/THIRD-PARTY-LICENSES.txt` and `ginux/NOTICE` exist.
  - LevitateOS: every installed RPM's `%license` files exist (`rpm -qL` against the rootfs db).
- **Existing install scenarios** (`testing/install-tests`: `test-live-ssh`, `install`, `test-installed-boot`, `desktop-boot`) on both variants. They boot the live and installed initramfs, so they prove the from-source busybox in real boots.
- **New scenario `busybox-reproducible`**, local, no VM. It builds `busybox-static` twice from the mirrored bundle in clean work folders and compares SHA-256. It also extracts the published bundle into an empty folder and builds from it alone, which proves the mirror holds complete corresponding source.
- **`release publish` gate:** publish to a scratch fork with one mirror URL removed from `index.tsv`. It must refuse before `channel`, and must pass with `--promote-without-sources`, with the reason visible in the release body.
- **Two-OS publish on the scratch fork:** build both distros from an empty `index.tsv`, then publish LevitateOS, then AcornOS. The second publish must upload its shared files (busybox, musl, Rocky runtime sources) to its own bucket and pass the HEAD check without the override.
- **Runtime image list:** after the build, `SOURCES.txt`'s `rocky-runtime-source-packages` group must name a source for every RPM in `product-ci.json` `sources` (gcc, make, git-core, xorriso and the rest) and a `rustc-<ver>-src` entry. The source step itself fails before writing if one is missing. That is the fail-before check: on today's tree the group does not exist.
- **Withdraw:** on the scratch fork, `release withdraw <os> 1` must refuse while `stable.json` names serial 1, and must delete only the ISO and boot assets once it names 2. `recupdate check` against the fork must still verify serial 1's `release.json`.
- **`cargo xtask release sources-check levitateos 1` and `acornos 1`** after the backfill: every row returns 200 with the right size. The weekly CI job runs the same.
- **`cargo xtask release recipe` (without `--publish`):** the tarball, RPM, deb and apk carry `THIRD-PARTY-LICENSES.txt` for recipe and Ginux, and the deb has `copyright`. The RPM `License` tag equals the computed expression. The crate list matches `cargo tree -e normal --target x86_64-unknown-linux-musl` for the shipped binaries.
- **CI (quick):** `check-licences.sh` in the recipes repo. `recipe info` on the three changed recipes (`rhai-compile-check`).
- **Upgrade path:** the 1.0-to-next update scenario from topic `03-security-update-process`, extended with one assertion: after the update, the booted initramfs's `/bin/busybox --help` first line names the new version, and `/usr/share/licenses/levitate-tools/` exists.

## Owner decisions

- **D1 Where the source lives.** *Recommended:* a new public repo `LevitateOS/sources`, with GitHub release buckets plus `index.tsv`, content-addressed and shared across releases. Alternatives: per-release assets in `LevitateOS/releases` (simple, but duplicates tens of GB per release), or R2 (costs money and needs credentials). **Settled 2026-12-07:** `LevitateOS/sources` on GitHub; the pin mirror (05.1) is GitHub release assets in the same org too; no R2.
- **D2 Mirror everything or only copyleft.** *Recommended:* everything. Binary pins (topic 05, `LevitateOS/mirror`) and sources (`LevitateOS/sources`) share the local builder store and the GitHub host; each repository keeps its own layout.
- **D3 Collect sources in every build.** *Recommended:* yes, with the store as cache and `--no-sources` for quick local builds. Such builds cannot be published.
- **D4 Busybox build.** *Recommended:* busybox.net 1.37.x with musl built from source in the Rocky linux-deps root, one reproducible static binary for both variants. Config is upstream `defconfig` plus `CONFIG_STATIC=y` and `CONFIG_TC=n`. The init applets are a hard check; other drops from today's applet list are written down with a reason.
- **D5 AcornOS licence files.** *Recommended:* harvest them from the mirrored source bundles, with the override file. Not from `-doc` subpackages.
- **D6 Gate overrides.** *Recommended:* `--promote-without-sources "<reason>"` on `release publish` and `LEVITATE_LICENCE_GAPS=allow` on the build. Any use is written into the signed notes and the release body.
- **D7 Offer wording.** *Recommended:* the mirror is the primary route (§6(d)), and the written offer stays as a second route. Both run while the release is offered for download and for at least three years after; the store's retention rule uses the same words.
- **D8 Recipe's Rocky runtime images.** *Recommended:* include them now, in `SOURCES.txt` for both OSes, in the backfill and on `recipe-runtime-*` prebuilt releases, listed from the image manifests (base rpmdb, merged RPMs, Rust source). They ship inside both ISOs and were never listed.
- **D9 Backfill 1.0.** *Recommended:* yes. Add `SOURCES-MIRROR.txt` to `levitateos-1` and `acornos-1` and one line to each release body. This edits published release pages, so it needs a yes to push.
- **D10 Notice generator.** *Recommended:* the in-repo `notices.rs`, which uses the vendored trees and `cargo metadata`. Alternative: `cargo-about`, which adds a tool.
- **D11 Licensing review.** *Recommended:* have the offer text, the `SOURCES.txt` layout and one AcornOS `INDEX.txt` reviewed by someone who knows licensing before anything is called production (`release-readiness.md:208`). The owner has arranged the reviewer.
- **D12 Order against security releases.** *Recommended:* follow `03-security-update-process` D9. Do not hold serial 2 or 1.1. Ship each part that is ready, and state any remaining gap in the release notes through D6's override.
- **D13 Withdraw 1.0 boot media.** *Recommended:* yes. **Settled 2026-12-07:** once 1.1 (serial 2) of an OS is on `stable`, delete the 1.0 ISO and `boot.tar.zst` from `<os>-1` and point its body at the newest release; keep the manifest, signature, source lists, base and parts. This replaces 11.3 (keep the 1.0 ISOs marked superseded) and the later download-page step of 16.6; their notice and warning cover the time before the withdrawal. busybox.net has been asked for the 1.35.0 config; if it comes, it is mirrored, and the withdrawal still happens.

## Dependencies and size

- **Needs:**
  - `03-security-update-process`, for an AcornOS update path that actually delivers the new base and boot parts to 1.0 systems.
  - `02-release-key-and-channel-trust`, because publish changes touch the same `release.rs` steps. Land them together or in order.
- **Shares with:**
  - the binary pin mirror topic (ACO-05, REC-07): same local builder store, same GitHub org and `gh` upload; the pin mirror is its own repository `LevitateOS/mirror` with its own daily check;
  - `06-repo-licences-and-trademark`: desktop-apps and recipes licence files. This design adds the notices for tools, TUI, recipe and Ginux that 06 leaves to REC-19.
- **Unblocks:** B3 and B5, and so the audit's "before any further release" item 5. It also makes 1.0 rebuildable from held source.
- **Size: L.** Parts:
  - store, collection and gate: M;
  - AcornOS licence harvest: M;
  - busybox from source: S;
  - notices and recipe-pm tag: S;
  - REC-39: S;
  - 1.0 backfill: S, but the download is large;
  - 1.0 withdraw: S.
  It becomes XL if the Rocky runtime images (D8) turn out to need source-tree work beyond reading the base rpmdb and the merged RPMs' headers.

## Review response

- Runtime image list from the finished rpmdb misses the merged RPMs and Rust (major): accepted. Confirmed in `tools/recipe/bootstrap/README.md:15-20` and `product-ci.json` `sources`. The list now comes from the image manifest: base rpmdb before pruning, each `rpms` entry's `SOURCERPM`, and `rustc-<ver>-src`. Same rule for the minimal image and the backfill. Section 2, Problem, D8, Verification.
- Planned bucket URLs break the second OS's publish when both are built first (major): accepted. Upload is now decided per planned URL; `index.tsv` may map one SHA-256 to several buckets. A two-OS publish check is added on the scratch fork. Sections 1, 3, 6, Verification.
- 1.0 boot media stay downloadable with an unsourced busybox (major): accepted. New `release withdraw` deletes the 1.0 ISO and `boot.tar.zst` once serial 2 is on stable, with a check that the channel no longer names 1 and an override. Ask busybox.net for the config first. Section 6, Installed 1.0 systems, new D13.
- Fedora fetch order and signature check do not fit (minor): accepted. Order is now store, Koji signed, Fedora updates source tree, release source tree, unsigned Koji; an unsigned copy is accepted after the NEVR check and recorded as `"signature": "none"`. Section 2.
- Busybox `defconfig` enables `tc`, which fails on headers 6.12; strict applet check conflicts; `bzip2` tool missing (minor): accepted in part. `CONFIG_TC=n` is in the config, `applets.expected` lists deliberate drops, and `verify()` is strict only for the init applets. The `bzip2` point is declined: Recipe's extract helper reads `.tar.bz2` itself (`tools/recipe/src/helpers/build/extract.rs:229,248`), so no `bzip2` program is needed. Section 5.
- APKBUILD evaluation environment unstated; record string not binary-safe or fit for large files (minor): accepted. The abuild variables and no-op helpers are named. Harvested files move to a `licence_files` directory input; the record string stays for generated text. Sections 2 and 4, Changes.
- Build scripts not tied to a release (minor): accepted. One `levitate-build-<commit12>.tar` per release (os-recipes, variants, LICENSES, recipes submodule) replaces the separate kernel and busybox build tars, and the `SOURCES.txt` header names both commits. Sections 2, 3, 5.
- Retention rule cannot be measured (minor): accepted. Section 1 and the offer now both say: kept while any referencing release is offered, and at least three years after. Sections 1 and 6.
- Brief fact, recab ships outside base: checked. recab is an overlay tool put in place by `recsetup --boot ab` (`live_tools.rs:34-51`, `tools/recstrap/src/lib.rs:11-15`); base leaves it out. Nothing updates it. The design now relies on the 1.0 recab only to unpack the new `boot.tar.zst`, puts recab's notice in base with the rootfs tools, and links the 1.0 tools notice on the website. Sections 7 and Installed 1.0 systems.
- Owner, 2026-12-07: conflicts settled. The source store and the pin mirror are both GitHub release assets in the LevitateOS org, no R2 (Option 3, section 1, D1, D2, Dependencies). 04.13 wins over 11.3 and 16.6: the 1.0 ISO and `boot.tar.zst` are withdrawn after 1.1 is on `stable` (section 6, Installed 1.0 systems, D13).
- Brief fact, no unit tests: kept. All checks are build-time gates, `cargo xtask` checks, scenarios and scratch-fork runs.

