# Standalone Recipe: signed packages, installer correctness, updates, sudoers handling

Findings covered: OS-11 (high), REC-03 (high), REC-04 (high), REC-12 (medium), REC-17 (medium), REC-18 (medium), REC-29 (low), REC-31 (low), REC-34 (low)

Design only, 2026-12-07. Nothing here is built. Paths are relative to the superproject unless they start with `tools/recipe/` or another submodule.

## Problem

### What is published and what is in the tree

There are two different things, and the audit mixes them in places.

- **Published:** recipe-pm 0.2.0 (2026-11-17). Its assets are the tarball, the `-usr` tarball, RPM, deb, apk, `SHA256SUMS` and `provenance.json` (read with `gh release view 0.2.0 -R LevitateOS/recipe`). There is no `install.sh` asset, no signature, no guard, no allowlist and no sudoers rule. 0.2.0 ran builds in user namespaces and shipped an AppArmor profile, `/etc/apparmor.d/recipe-ginux`, as a deb conffile loaded by a `postinst` (`git show 06c98e13:xtask/src/tasks/recipe_release.rs`, lines 26-27, 603-609, 676).
- **In the tree, unreleased:** Recipe on Ginux's public lifecycle, with the guard `/usr/libexec/recipe/recipe-ginux-guard`, the allowlist `/usr/libexec/recipe/runtime-images` and a sudoers rule (`tools/recipe/CHANGELOG.md`, "Unreleased"). `tools/recipe/Cargo.toml:4` still says 0.2.0.

**Correction to the audit:** REC-04, REC-12 and REC-34 exist only in the tree. No published package contains a sudoers rule or root-run Ginux files. They become real with the next release built from HEAD, so they must be fixed before it. REC-03/OS-11 and REC-18 affect people today.

### REC-03 / OS-11: nothing is signed

- `xtask/src/tasks/recipe_release.rs:283-293` writes `SHA256SUMS` in plain text. `publish()` uploads it next to the packages from the same release (`:1115-1117`). Nothing signs anything.
- `tools/recipe/scripts/web-install.sh:603-628` downloads `SHA256SUMS` from the same release and compares the package against it. That only catches a broken download.
- `web-install.sh:644-645` says "The packages are not signed yet". It installs with `zypper --no-gpg-checks` (`:650`), `tdnf --nogpgcheck` (`:651`) and `apk add --allow-untrusted` (`:663`). The release notes tell Alpine users the same (`recipe_release.rs:1073`).
- The package installs root-run programs (the guard and the Ginux helper, `tools/recipe/src/bin/recipe/runtime.rs:617-626`). So whoever can change the release assets gets root on every machine that installs or upgrades.
- The project already has an Ed25519 scheme for OS releases. Raw 32-byte public keys, and a `.sig` file holding a base64 signature over the exact bytes (`tools/recupdate/src/release.rs:153-180`, `:279-295`; signer `xtask/src/tasks/release.rs:140-143`). Design 02 (`02-release-key-and-channel-trust.md`) adds an encrypted key tool, a root key and multi-line `.sig` files. Recipe-pm uses none of it.

### REC-04: the tarball breaks on read-only `/usr`

- `web-install.sh:107-132` sends SteamOS, Bazzite, Bluefin, Aurora, KDE Linux, MicroOS, Aeon, Kalpa, SLE Micro, Fedora Atomic variants, any ostree system and any read-only `/usr` to the tarball, "which installs into /usr/local".
- But `recipe runtime stage` puts the guard, the helper, the image tool, the runtime, the allocator and the allowlist at fixed `/usr` paths whatever the prefix (`runtime.rs:611-626`, `:657-667`). The paths are compiled constants in three programs: Recipe (`tools/recipe/src/runtime.rs:11-45`), the guard (`tools/recipe/src/bin/recipe-ginux-guard.rs:49`, `:64`) and Ginux's CLI (`tools/ginux/crates/ginux-cli/src/lib.rs:19`). The Ginux helper also runs the image tool and runtime from `/usr/libexec/ginux/` (`tools/ginux/docs/packaging.md:49-53`).
- So the `/usr/local` tarball contains `root/usr/libexec/...` and `root/usr/lib64/...`. Its `install.sh` runs under `set -eu` (`recipe_release.rs:800`) and copies every file (`:837-851`). The first write into read-only `/usr` stops the script.
- It writes the manifest only after all files (`:853-858`). After a failure, the files already copied stay, and `uninstall.sh` refuses to run because the manifest is missing (`:906-909`).
- `web-install.sh:344` then looks for the root-run files at `$prefix${f#/usr}`, for example `/usr/local/libexec/ginux/ginux-helper`. The tarball does not contain that path. The code is dead, and its warning at `:352` blames the wrong cause.
- An upgrade has the same weak point. It overwrites files in place, so a failure halfway leaves a mix of two versions.

### REC-12: the sudoers opt-out does not work

- The release task stages all three trees with `--sudoers wheel` or `--sudoers sudo` (`recipe_release.rs:228-233`). `runtime.rs:697-706` then writes `etc/sudoers.d/recipe-ginux` into the tree. It is a conffile in the RPM and deb (`recipe_release.rs:28`, `:713-714`, `:748`) and a `backup`/`conf_files` entry in the AUR and Void files (`:980`, `:1033`). The tarball `install.sh` copies it and rewrites `wheel` to `sudo` with `sed` (`:861-870`).
- `RECIPE_SUDOERS_GROUP=none` (`web-install.sh:57-59`) only skips the installer's own second write (`:374-381`). It then prints "No sudoers rule (RECIPE_SUDOERS_GROUP=none)" (`:376`), which is false: the package already put the rule there.
- The rule is not passwordless root. It lets the admin group run the guard, which allows only Recipe's instance verbs on `recipe-<uid>-*` instances from allowlisted images (`tools/recipe/data/sudoers-recipe-ginux`). The template states the remaining exposure.
- Recipe needs the rule for any non-root build that starts a program. `Ginux::require_privilege` asks `sudo -n -l` and stops with a startup error that names the way forward (`tools/recipe/src/ginux.rs:323-366`). Without the rule, a group member must run `sudo recipe ...`, which installs for everyone.

### REC-34: the rule is not always checked

- `web-install.sh:400` runs `visudo -cf` only when `visudo` exists. Without it, the rule is installed unchecked.
- The tarball `install.sh` never checks it, and its `sed` edit (`recipe_release.rs:867`) is unchecked too.
- The packages carry a file that was never checked on the target host. `put_sudoers` runs `visudo` only when staging into `/` (`runtime.rs:716-760`), never for package trees.

### REC-17: no update path

- The `recipe` binary has no update command and no notice (`tools/recipe/src/bin/recipe/cli.rs`; `recipe updates` covers installed software only, `:237-252`).
- Installs from local RPM, deb or apk files are not tied to any repository. The system's own updater never sees a new recipe-pm.
- The only way to update is to run the installer again. Nothing tells the user to.

### REC-18: the installer and the release do not match

- `levitateos.org/recipe/install.sh` is a redirect to `raw.githubusercontent.com/LevitateOS/recipe/master/scripts/web-install.sh` (`docs/website/public/_redirects:1`). It downloads from `releases/latest/download` (`web-install.sh:537-541`), which is 0.2.0.
- The master script expects the guard and allowlist (`:252-255`, `:341-454`) and runs `recipe runtime fetch` (`:465`). 0.2.0 has neither the files nor that layout. So today's one-line install of 0.2.0 prints warnings about missing files, and its last step runs a command 0.2.0 does not understand in that form.
- `RECIPE_VERSION=<v>` (`:52-53`) makes it worse: any old release is installed by the newest script.

### REC-29: the text describes a flow that no longer exists

- `recipe_release.rs:27` (package description), `:882-884` (tarball `install.sh`), `:956-958` (`README.txt`) and `:1061-1064` (release notes) all say the first recipe run downloads the image (about 330 MB) into the user's `~/.cache` and imports it.
- In the tree, a non-root run cannot import. The guard has no `import-image`. A non-root run stops and says to run `sudo recipe runtime fetch` (`tools/recipe/src/ginux.rs:183-190`). The installer does the import as root (`web-install.sh:457-468`).
- The numbers disagree. `web-install.sh:27` says "about 1.3 GB downloaded". Other docs say 1.3 GB on disk once imported (`docs/recipe-standalone-release.md:54`, `tools/recipe/README.md:859`). The download is the compressed `image.oci.tar.zst` asset. The runtime release for the current image digest does not exist yet (`gh release view recipe-runtime-<key16> -R LevitateOS/prebuilt` says "release not found"), so nobody has measured the size.
- The website has the same stale text. `docs/website/src/components/pages/RecipePage.astro:148` says "~330 MB", `:147` describes the removed AppArmor profile, and `:141` shows `apk add` without `--allow-untrusted`, which fails for an unsigned apk.

### REC-31: x86_64 only

- `web-install.sh:483-487` stops on anything other than x86_64. The release task accepts only static x86_64 ELF files (`recipe_release.rs:372-387`). The Ginux runtime is an x86_64 interpreter (`tools/ginux/crates/ginux-init/src/main.rs:13412`).
- The website (`RecipePage.astro:145`) and README (`tools/recipe/README.md:294`) already say x86_64. The installer message gives no way forward.

## Constraints and prior decisions

- Recipe is the package manager and Ginux the sandbox. No Flatpak and no app store. The standalone release carries both.
- No feature calls an AI model. Self-update is a plain download, a signature check and the installer.
- Nothing downloads or applies an update unless the person asks (`docs/release-engineering.md` §7). On foreign distros we install no timers and no daemons.
- recab rule "nothing old stays" applies to the release layout too. The old sudoers handling and the dead copy code in `web-install.sh` go.
- No compatibility layers for unreleased formats. The sudoers-in-package layout was never released, so it is removed outright.
- Text gives facts and the way forward. Every gate has an override, named in the message.
- CI runs quick checks only. Real installs run locally in libvirt session VMs.
- AcornOS stays small and musl. Nothing here changes AcornOS. On LevitateOS and AcornOS, Recipe is part of the OS and updates with the OS release.
- Design 02 owns key storage, the key tool, the `.sig` format and the root key. This design reuses them and invents none of its own.
- Ginux is upstream code with its own maintainer. Its fixed `/usr/libexec/ginux/` paths are not ours to change in this design.

## Options considered

1. **Sign only the native packages (RPM GPG, apk RSA, nothing for deb).** Rejected as the main fix. `dnf install ./file.rpm` does not check signatures by default, apt never checks a local `.deb`, and apk checks only against `/etc/apk/keys`. A signature that the install tool ignores protects nothing on first install. It also needs two new key types. Deferred (**D5**).
2. **Signed dnf, apt and apk repositories, so the distro's updater updates recipe-pm.** Rejected for now. That is three repositories to host and sign. The user must import a key and add a repository first. The tarball and image-based hosts would still need something else. Too much for a tool with almost no users (**D6**).
3. **Sign `SHA256SUMS` with Ed25519 and verify it in `install.sh` with OpenSSL.** Chosen. One signature covers every asset. It uses the same key form as OS releases. OpenSSL 3 can verify raw Ed25519 (`openssl pkeyutl -verify -rawin`), and it is present on Fedora, RHEL 9+, Debian 12+ and Ubuntu 22.04+.
4. **Also ship an SSHSIG signature so `ssh-keygen -Y verify` works without OpenSSL.** Rejected. It is a second format to produce and test. A host with neither tool gets a clear message and an override.
5. **Make Ginux find its helper tools relative to the helper, so everything can live under `/usr/local`.** That would make full Ginux runs work on read-only `/usr`. But it changes the security model of upstream root-run code (the path to every root-run file must be root-owned all the way up). Deferred as an upstream proposal. Image-based hosts get a working route without it (below).
6. **Make the sudoers rule opt-out (installed by default, `none` really removes it).** Close second. Rejected as the default because the rule widens what an admin can do without a password, and a one-line installer should not add that silently. Kept as the answer when the person says yes (**D3**).
7. **Drop `sudo -n` and let sudo ask for a password during a build.** Rejected. The `ginux` CLI calls sudo with piped streams and no terminal, and a password prompt in the middle of a build is a worse experience than one clear rule.
8. **A `recipe self-update` that reimplements the installer in Rust.** Rejected. It would be a second copy of the package-type logic. Self-update instead verifies and runs the new release's own `install.sh`.
9. **Serve `install.sh` from the website (copied in at each release).** Chosen. The script holds the pinned keys. If it came from the release assets, whoever can change those assets could swap the script for one with no check, and the signature would protect nothing on a first `curl | sh` install. The website deploys through Cloudflare Pages with its own credential (`docs/website/package.json:13`, `wrangler pages deploy`), which is a different write path from GitHub release uploads. An attacker then has to break into both places. The release asset `install.sh` still exists, for self-update and for pinned older versions, and both of those check it against the signed `SHA256SUMS` before running it (**D2**).
10. **Redirect `levitateos.org/recipe/install.sh` to `releases/latest/download/install.sh`.** Rejected. It is simpler and always matches the release, but it puts the pinned key on the same origin as the assets it protects (see option 9).

## Design

### 1. Keys

- A separate release key for recipe-pm, created with design 02's tool: `levitate-release-key keygen --name recipe-2026-12 --role release --out ~/.config/levitate/release-keys/recipe-2026-12.age`. It is kept and backed up like the OS release key.
- Design 02's root key (`2026-12.root`) is also trusted, for recovery only.
- Public keys live in `tools/recipe/keys/`: `recipe-2026-12.pub` and `2026-12.root.pub`, one base64 line each, the same format as `distro/keys/release/`.
- The keys are compiled into `recipe` (`include_str!`) and written into `install.sh` at release time as PEM (the fixed SPKI prefix `302a300506032b6570032100` plus the 32 bytes, base64).
- Why a separate key: a leak of the recipe-pm key then cannot sign an OS release, and the other way round (**D1**).

### 2. Release assets (built by `cargo xtask release recipe`)

Every release has:

| Asset | New? | What |
| --- | --- | --- |
| packages, tarballs | changed | see sections 4 and 5 |
| `install.sh` | new | `web-install.sh` with `@VERSION@`, `@LAYOUT@` and `@KEYS_PEM@` filled in. The same bytes are copied to the website (section 3) |
| `SHA256SUMS` | changed | now also lists `install.sh` and `recipe-pm.json` |
| `SHA256SUMS.sig` | new | design 02 `.sig` format: one or more base64 Ed25519 signature lines over the exact bytes of `SHA256SUMS`. This is the only signed file |
| `recipe-pm.json` | new | the update manifest, see below. Covered by `SHA256SUMS`, so it has no signature of its own |
| `provenance.json` | changed | adds the signer key name |

`recipe-pm.json`:

```json
{
  "schema": 1,
  "package": "recipe-pm",
  "version": "0.3.0",
  "published": "2027-01-10T12:00:00Z",
  "layout": 2,
  "arch": "x86_64",
  "runtime": { "reference": "local/recipe-compiler@sha256:…", "download_bytes": 0, "imported_bytes": 0 },
  "assets": { "install.sh": { "sha256": "…", "size": 0 }, "recipe-pm-0.3.0-1.x86_64.rpm": { "sha256": "…", "size": 0 } }
}
```

- `layout` is the installer contract: which files exist where. It is 2 for the first release built from this design (0.2.0 counts as 1). It changes only when a file the installer touches moves.
- `runtime.download_bytes` is the size of `image.oci.tar.zst` in the runtime release, read by `check_runtime_release` (`recipe_release.rs:456-465`). `imported_bytes` is measured once with `publish-runtime` and kept in that release's `provenance.json`. All human text takes its numbers from these two fields.
- Signing: `release recipe --publish` signs `SHA256SUMS` through the key tool library (passphrase from `/dev/tty`, as in design 02 §3). Before upload it verifies the signature again against `tools/recipe/keys/*.pub` and refuses to publish on a mismatch. A build without `--publish` is left unsigned and named unofficial, as today.
- One signed file is enough. `recipe-pm.json` and `install.sh` are lines in `SHA256SUMS`, so a reader verifies `SHA256SUMS` once and then checks each file's hash against it.

### 3. The installer (`install.sh`, from `tools/recipe/scripts/web-install.sh`)

**Where it comes from.** `levitateos.org/recipe/install.sh` is a static file of the website, `docs/website/public/recipe/install.sh`. The release task writes it there with the same bytes as the release asset, and the site is deployed after the release is published. The redirect line in `_redirects:1` is deleted. The website's deploy credential is separate from GitHub's (option 9), so changing the release assets alone does not change what a first `curl | sh` runs. Each script knows its own release (`RELEASE=@VERSION@`). It downloads from `releases/download/$RELEASE/`, never from `latest`. So the script and the layout always match (REC-18).

The website copy and the release asset must not drift. The website CI gets a quick check: it reads `RELEASE=` from `public/recipe/install.sh`, fetches that release's `SHA256SUMS` and `SHA256SUMS.sig`, verifies the signature with OpenSSL against `tools/recipe/keys/*.pub`, and compares the `install.sh` line with the file's hash. The Recipe page shows the key fingerprint and the manual route (download `install.sh`, `SHA256SUMS` and `.sig`, verify with the printed `openssl` command, read, run).

**`RECIPE_VERSION=<v>`.** When `<v>` is not the script's own release, the script fetches `SHA256SUMS` and `SHA256SUMS.sig` of release `<v>`, verifies them as in the steps below, downloads `<v>`'s `install.sh`, checks its hash against that file, and runs it with the same environment. So a pinned older version is still checked. A release without an `install.sh` asset (0.2.0) has none and no signature. The script then stops, says so, and gives the manual steps from that release's notes. Override: none needed, because the message names the working steps.

**Verification steps, in order.**

1. Fetch `SHA256SUMS` and `SHA256SUMS.sig`.
2. Check for OpenSSL 3 or newer (`openssl version`). If it is missing or older, and a Recipe of layout 2 or newer is installed (its `share/recipe/release` file exists), verify through it instead: `recipe self-update --verify SHA256SUMS SHA256SUMS.sig` (section 7). That binary carries the pinned keys too, so an upgrade on Alpine needs no OpenSSL. Otherwise stop with: "Checking the release signature needs OpenSSL 3 (`dnf install openssl`, `apt install openssl`, `apk add openssl`). To install without checking the signature, run again with RECIPE_INSTALL_UNVERIFIED=1." (**D7**).
3. Write the pinned PEM keys to the private temp folder. For each line of the `.sig`, base64-decode it (`openssl base64 -d -A`) and run `openssl pkeyutl -verify -pubin -inkey K -rawin -in SHA256SUMS -sigfile S` for each key. One success is enough. If none succeeds, stop: "SHA256SUMS of release <v> is not signed by a Recipe release key; not installing." No override for a bad signature. `RECIPE_INSTALL_UNVERIFIED=1` skips only a missing tool, never a failed check.
4. Find the asset line. Check that its file name contains `-$RELEASE` (this stops an older signed `SHA256SUMS` from being replayed under the tag).
5. Download, check SHA-256, install.

`RECIPE_INSTALL_FILE=<path>` and `RECIPE_INSTALL_SUMS=<path>` are how `recipe self-update` hands over a package and a `SHA256SUMS` it has already verified and checked itself (section 7). With both set, the script skips steps 1 to 3 and the download, checks the file's hash against the given `SHA256SUMS`, and prints "using <path>, checked by recipe self-update". A person can set them by hand too; that is their own override, and the line says what was skipped.

`RECIPE_RELEASE_URL` and `RECIPE_RELEASE_KEYS=<file>` override the release folder and the keys, for the CI check and the VM scenarios. When set, each prints a warning line.

The `--dry-run` output lists these steps.

**Routing.** This replaces `web-install.sh:107-132`.

| Host | Route |
| --- | --- |
| ostree (`/run/ostree-booted`): Silverblue, Kinoite, Bazzite, Bluefin, Aurora, CoreOS, … | RPM via `rpm-ostree install <file>`. Prints that a reboot is needed, and the commands to run after it. |
| `opensuse-microos`, `-aeon`, `-kalpa`, `sle-micro*` | RPM via `transactional-update -n pkg install <file>`. Reboot, then the same steps. |
| SteamOS, KDE Linux, NixOS, any other read-only `/usr` | tarball in **CLI-only mode** (section 5): recipes that start no program work. The script says up front that Ginux runs need root-run files in `/usr`, which this host does not allow. |
| everything else | unchanged (rpm, deb, apk, tarball) |

`RECIPE_INSTALL_TYPE=tarball` still forces the CLI-only tarball on an ostree host (**D4**). The host check comes before the type: on an ostree or MicroOS-family host, type `rpm` (forced, or passed by self-update) always means the image route below. Plain `dnf` or `zypper` cannot write there anyway.

**Exact commands on image-based hosts.**

| Host | First install | Upgrade (recipe-pm already layered) |
| --- | --- | --- |
| ostree | `rpm-ostree install <file>` | `rpm-ostree uninstall recipe-pm --install <file>`, one transaction. A second `rpm-ostree install` of a local package with the same name can be refused, so the upgrade never uses it. The script finds a layered `recipe-pm` in `rpm-ostree status --json` (`requested-local-packages`). |
| MicroOS family | `transactional-update -n pkg install --allow-unsigned-rpm <file>` | the same command; zypper upgrades a newer local RPM in place |

`--allow-unsigned-rpm` is zypper's per-command form of the `--no-gpg-checks` the plain zypper route already uses (`web-install.sh:650`). The MicroOS scenario confirms it. Both routes print that the new Recipe starts after the reboot and that the old one runs until then.

**After the package, the script only checks the files. It no longer copies or writes them.** The package or the tarball's own `install.sh` places every file. The script checks that each root-run file exists, is root-owned and is not group- or world-writable. It reports what is missing and why (read-only `/usr`, CLI-only mode). The copy branch at `:341-361` and its wrong path at `:344` are deleted. So is `ginux_allowlist` (`:431-454`, called at `:704`): `recipe runtime stage` already writes the allowlist into every package tree (`tools/recipe/src/bin/recipe/runtime.rs:657`), and `recipe runtime fetch` adds a reference only when it is missing (`tools/recipe/src/runtime.rs:546-560`). A second write from the script would also fail on rpm-ostree hosts, where `/usr` is read-only at run time. The allowlist is checked like the other root-run files. The `chown`/`chmod` fix-ups stay, for an existing file only.

**Sudoers (REC-12, REC-34).** The packages carry no rule (section 4). The script asks once, on `/dev/tty` when a terminal exists:

```
Let members of the group wheel run Recipe's sandbox without a password?
This adds /etc/sudoers.d/recipe-ginux. It allows only Recipe's own sandbox
commands, not root. Without it, builds need 'sudo recipe ...'. [y/N]
```

- Yes: runs `recipe runtime sudoers wheel` (section 6).
- No, or no terminal: no rule. The script prints the one command that adds it later.
- `RECIPE_SUDOERS_GROUP=<group>` answers yes for that group without asking. `RECIPE_SUDOERS_GROUP=none` answers no and also removes an existing rule (`recipe runtime sudoers --remove`). The message then states exactly what happened.
- On an upgrade from layout 2 or newer (a `share/recipe/release` file found), the script does not ask. An existing rule is refreshed for the group it names. No rule is added.
- On an upgrade from 0.2.0 (layout 1: package `recipe-pm` installed, or `/usr/local/share/recipe/install-manifest` present, and no release file), the script asks as on a fresh install. 0.2.0 ran non-root builds in user namespaces without any rule, so without one those builds now stop. Before the question it prints: "Recipe 0.2.0 ran builds in user namespaces. This version runs them through Ginux, which needs root or a sudoers rule. Without the rule, builds that start a program need 'sudo recipe ...'." With no terminal, the upgrade summary repeats this with the `sudo recipe runtime sudoers <group>` command.

**Leftovers from 0.2.0 on upgrade.** These are removed, each with one printed line:

- If `/etc/apparmor.d/recipe-ginux` exists and its SHA-256 is the one 0.2.0 shipped (listed in the script), the script runs `apparmor_parser -R` and deletes the file. A changed file stays, with a warning that names it.
- Per-user image caches under `~/.cache/recipe/images` are not touched. The script prints their path, because it cannot know every home folder.

**Runtime import.** Unchanged in behaviour (`recipe runtime fetch` as root, `RECIPE_INSTALL_IMPORT=0` to skip). The message uses the sizes from `recipe-pm.json` instead of a fixed number.

**Arch (REC-31).** The message becomes: "Recipe is published for x86_64 only, because the Ginux runtime runs x86_64 programs only. This machine is <arch>. Nothing was changed."

### 4. Packages (RPM, deb, apk, AUR, Void, `-usr` tarball)

- No sudoers rule. `stage()` is called without `--sudoers` (`recipe_release.rs:228-233` loses the group column), `CONFFILES` loses `SUDOERS` (`:28`), and `backup=` and `conf_files` lose it (`:980`, `:1008`, `:1033`). The separate `stage-deb` tree, which exists only for the group name, goes away. The deb is built from `stage-usr`.
- A new file `usr/share/recipe/release`, two lines: `version=0.3.0` and `type=rpm|deb|apk|tarball|aur|void|packager`. The release task writes it into each format's file list. The `-usr` tarball, which distro packagers build from, gets `type=packager`. The OS builder does not write it. Its absence means "this Recipe is part of the OS".
- Only `rpm`, `deb`, `apk` and `tarball` are self-updated, because only those come from `install.sh`. `aur`, `void` and `packager` are owned by another package manager. Self-update refuses there and names it (section 7). This keeps a second copy out of `/usr/local`.
- Removal takes the sudoers rule with it. The rule is no longer a package file, so the packages get a removal step: RPM `%postun` when `$1 = 0`, deb `postrm` on `remove` and `purge`, apk `post-deinstall`, AUR and Void `post_remove`. It deletes `/etc/sudoers.d/recipe-ginux` only when that file carries Recipe's marker line (section 6), and never on an upgrade. A rule someone edited by hand and stripped of the marker stays, and the step prints its path.
- The package description, `README.txt` and release notes are rewritten from the real flow (section 8).
- Package signatures: none for now (**D5**). The release notes say that the signature check is on `SHA256SUMS`, and show the manual `openssl` command for people who download by hand. `apk add --allow-untrusted` stays, with that explanation next to it.

### 5. The `/usr/local` tarball

New layout inside `recipe-pm-<v>/`:

```
install.sh  uninstall.sh  README.txt
root/usr/local/...           CLI, docs, sources, share/recipe/{release,runtime/...}
root/etc/profile.d/recipe.sh
system/usr/libexec/recipe/recipe-ginux-guard
system/usr/libexec/recipe/runtime-images
system/usr/libexec/ginux/{ginux-helper,ginux-image,ginux-runtime}
system/usr/lib64/ginux/libginux_allocator.so
```

The release task splits the staged tree: every path that `runtime.rs` writes with `under_root(...)` outside the prefix goes to `system/`. `uninstall.sh` is also installed as `/usr/local/share/recipe/uninstall.sh`, so removing Recipe needs no second download (fixes the remove hint at `web-install.sh:693`).

`install.sh` works in four phases:

1. **Plan.** Build the list of every file to install. Decide the mode. **Full** when every target directory of `root/` and `system/` is writable. **CLI-only** when `/usr` is read-only or not writable but the prefix is. **Stop** when the prefix itself is not writable; the message names the path. `--cli-only` forces CLI-only. Print the mode and the reason. Nothing is written yet.
2. **Stage.** For each file, first append `n <path>` to `$prefix/share/recipe/install-manifest.partial` (created first, one line per file, flushed each time). Then write the file as `<path>.recipe-new` next to its target, with its final mode. If any step fails, a trap removes every `.recipe-new` named in the partial manifest and the partial manifest itself, and the old install is untouched. Exit 1, naming the file that failed.
3. **Commit.** `mv -f` each `.recipe-new` over its target. Then write the final manifest (`f`/`d` lines, the format `uninstall.sh` reads today) by renaming a complete temp file over `install-manifest`. Remove the partial manifest.
4. **Clean.** Remove files that the old manifest lists and the new one does not (an upgrade from 0.2.0 drops its old files). Then remove directories this install created that are now empty.

If a commit-phase rename fails (rare, for example the disk is full), the script stops and prints which files are new and which are old. It keeps the partial manifest, so `uninstall.sh` can still remove everything.

`uninstall.sh` reads `install-manifest`, and if that is missing, `install-manifest.partial` (both `n` and `f` lines; it removes `<path>` and `<path>.recipe-new`). It stops only when neither file exists. The message then says which paths to check by hand. It also removes `/etc/sudoers.d/recipe-ginux` when the file carries Recipe's marker line, as the package removal steps do (section 4).

The tarball `install.sh` no longer touches sudoers. The `sed` edit at `recipe_release.rs:861-870` is removed. The rule comes from `recipe runtime sudoers`, which the web installer runs on a yes, and which `README.txt` names for manual installs.

### 6. `recipe runtime sudoers` (new verb, `tools/recipe/src/bin/recipe/runtime.rs`)

```
recipe runtime sudoers GROUP [--unchecked]
recipe runtime sudoers --remove
```

- Root only.
- Writes `/etc/sudoers.d/recipe-ginux` from `data/sudoers-recipe-ginux` through the existing `put_sudoers` with `live = true`: temp name starting with `.`, mode 0440, `O_NOFOLLOW`, `visudo -cf`, rename (`runtime.rs:716-771`).
- When `visudo` is not installed, it refuses: "visudo is not installed, so the rule cannot be checked before sudo reads it. Install sudo (it provides visudo), or pass --unchecked to write it anyway." `--unchecked` writes it and prints a warning. Without sudo there is no point in the rule anyway; the message says so.
- The written file starts with a marker line, `# recipe-ginux: written by Recipe; removed with Recipe`, added to `data/sudoers-recipe-ginux`. Removal (`--remove`, `uninstall.sh`, the package removal steps) keys on it.
- `--remove` deletes the file if it is a regular file, and says when there was none.
- The group must exist (`getent group`). Otherwise it stops and names the group.
- On an OS install (no `share/recipe/release`), it says the rule is part of the OS image and is set by the release, and stops. Override: `--force`, for someone who knows they want to change their own OS.
- `recipe runtime stage --sudoers GROUP` stays for the OS builder (`distro/builder/os-recipes/install-tools.rhai:165`). The release task stops using it.

The `require_privilege` message (`ginux.rs:329-333`) is shared by OS and standalone installs, so its way forward is chosen by the release file:

- standalone (release file present): "run `sudo recipe runtime sudoers wheel` (or `sudo` on Debian and Ubuntu) and add this user to that group, or run Recipe as root";
- OS install (no release file): "add this user to the wheel group (the OS ships the rule), or run Recipe as root".

Both keep the existing note that recipes that start no program run on the host without it.

### 7. `recipe self-update` (new command, standalone only)

```
recipe self-update --check      # any user; network only now
recipe self-update              # root; checks, then installs
recipe self-update --version V [--allow-downgrade]
recipe self-update --verify SUMS SIG    # any user; offline; used by install.sh without OpenSSL
```

- Reads `<prefix>/share/recipe/release`. If it is missing, it prints: "This Recipe is part of <PRETTY_NAME> and updates with it: run `sudo recab update` (A/B) or `sudo recupdate apply`." Exit 2.
- If the type is `aur`, `void` or `packager`, it prints who owns it and exits 2: "This Recipe was installed by <pacman and the AUR | xbps | your distribution's package>; update it there (for example `xbps-install -Su recipe-pm`)." `--check` still reports a newer release.
- Fetches `SHA256SUMS` and `SHA256SUMS.sig` from `https://github.com/LevitateOS/recipe/releases/latest/download/` (or `releases/download/V/` with `--version V`), 64 KiB limit each. It verifies the signature against the compiled-in keys with design 02's rule (any line, any trusted key). It uses `ring`'s Ed25519 verify, as `recupdate` does (`tools/recupdate/Cargo.toml:18-20`); `ring` 0.17 is already in `tools/recipe/Cargo.lock:1070` through TLS, so it only becomes a direct dependency. Then it fetches `recipe-pm.json` and checks its hash against `SHA256SUMS`. `RECIPE_RELEASE_URL` and `RECIPE_RELEASE_KEYS=<file>` override both for tests. When set, each prints a warning line on every use.
- The manifest must be for the release it was fetched as. Every package name in `SHA256SUMS` must contain `-<manifest.version>`. With `--version V`, `manifest.version` must equal V. A mismatch stops with both versions named.
- Compares versions by numeric order with its own `CARGO_PKG_VERSION`:
  - newer: it prints the version, the date and the notes link;
  - equal: "up to date";
  - older: "the channel names <v>, older than this <own>; not going back". It refuses unless `--version V --allow-downgrade` is given.
- Install: self-update downloads everything itself and lets the script only install.
  1. It downloads `install.sh` and checks its size and SHA-256 against the verified `SHA256SUMS`. It checks that the script's `RELEASE=` line equals `manifest.version`.
  2. It picks the package for its type (on an ostree or MicroOS host, the RPM), downloads it into a private root-owned temp folder, and checks its hash against the same `SHA256SUMS`.
  3. It runs `sh install.sh` with `RECIPE_INSTALL_TYPE=<type>`, `RECIPE_INSTALL_FILE=<package>`, `RECIPE_INSTALL_SUMS=<verified SHA256SUMS>` and stdin closed. The script installs that file and fetches nothing that matters for trust. No OpenSSL is needed, and `RECIPE_INSTALL_UNVERIFIED` is never set.
- Image-based routes need a reboot. The output says so, and says the old Recipe runs until then. The upgrade commands are the ones in section 3.
- `--verify SUMS SIG` checks a downloaded `SHA256SUMS` against the compiled-in keys and prints `ok <key name>`, or fails with exit 1. It writes nothing.
- No expiry on the signed `SHA256SUMS` (**D8**). The worst a replayed old one can do is hide a newer release. No downgrade is possible.

**Notice.** `recipe refresh` (already the explicit "go to the network" command) also runs the check and stores the result in `$XDG_CACHE_HOME/recipe/self-update.json`. `recipe updates` (offline) prints one line from that cache: "recipe-pm 0.3.0 is available (this is 0.2.1): `sudo recipe self-update`." `recipe updates --upstream` runs the check live. Nothing checks in the background.

### 8. Text (REC-29)

Every user-facing string about the first run states the real flow, using the numbers from `recipe-pm.json`:

> The installer downloads the runtime image (about X MB) once and imports it for the whole computer under `/var/lib/recipe/ginux` (about Y GB on disk). Only root can import it. If the installer skipped this, run `sudo recipe runtime fetch`.

Places to change:

- `recipe_release.rs`: `DESCRIPTION` (`:22-27`), tarball `install.sh` closing text (`:872-885`), `readme_txt` (`:940-967`) and `release_notes` (`:1046-1103`). The last two become templates filled with the sizes, and with the sudoers command from section 6.
- `web-install.sh`: header comment (`:26-30`).
- `docs/website/src/components/pages/RecipePage.astro`: `:141` adds `--allow-untrusted`, with a note that the signature check is on `SHA256SUMS`; `:147` (AppArmor) is deleted; `:148` uses the measured size.
- `tools/recipe/README.md:291-307`: signing, self-update and the sudoers question.
- `docs/recipe-standalone-release.md`: a status line pointing to this design.

## Changes by component

| Where | Change |
| --- | --- |
| `tools/recipe/keys/` (new) | `recipe-2026-12.pub`, `2026-12.root.pub` |
| `tools/recipe/src/bin/recipe/cli.rs` | `SelfUpdate { check, version, allow_downgrade, verify }`; `RuntimeCommands::Sudoers { group, remove, unchecked, force }` |
| `tools/recipe/src/bin/recipe/self_update.rs` (new) | fetch and verify `SHA256SUMS` (`ring`, made a direct dependency), manifest and version checks, package download and hash check, run `install.sh` with the local file, refusal for `aur`/`void`/`packager`, `--verify`, notice cache |
| `tools/recipe/src/bin/recipe/runtime.rs` | `sudoers` verb using `put_sudoers` live; `status` reports CLI-only mode and the release file |
| `tools/recipe/src/ginux.rs:329-333` | way-forward text chosen by the release file (standalone or OS) |
| `tools/recipe/data/sudoers-recipe-ginux` | marker line at the top |
| `tools/recipe/src/bin/recipe/` (`refresh`, `updates`) | write and read the self-update cache |
| `tools/recipe/scripts/web-install.sh` | release-pinned script with `@VERSION@`/`@LAYOUT@`/`@KEYS_PEM@`; OpenSSL verify, with `recipe self-update --verify` as fallback on upgrades; verified handoff for `RECIPE_VERSION`; `RECIPE_INSTALL_FILE`/`RECIPE_INSTALL_SUMS`; new routing (rpm-ostree, transactional-update, CLI-only) with the upgrade commands; copy code and `ginux_allowlist` removed; sudoers question, also on upgrades from 0.2.0; 0.2.0 leftover cleanup; new arch text |
| `xtask/src/tasks/recipe_release.rs` | no `--sudoers`; one usr stage; `share/recipe/release` per format; tarball split `root/` + `system/`; new `install.sh`/`uninstall.sh` (four phases, partial manifest); `install.sh` asset, and the same bytes written to `docs/website/public/recipe/install.sh`; `recipe-pm.json`; package removal steps for the sudoers rule; signing of `SHA256SUMS` and verify-before-publish through design 02's key library; text from sizes; AUR/Void lists without sudoers |
| `docs/website/public/_redirects:1` | deleted, after the first release that has the asset |
| `docs/website/public/recipe/install.sh` (new) | the release's `install.sh`, written by the release task |
| website CI | quick check: the copy's hash matches the signed `SHA256SUMS` of the release it names |
| `docs/website/.../RecipePage.astro` | text fixes; key fingerprint shown under "download, read, run" |
| `tools/recipe/CHANGELOG.md` | entries for all of the above |

Order of release: build and publish the next recipe-pm (with `install.sh`, the signature and `recipe-pm.json`). The release task has already written `docs/website/public/recipe/install.sh`. Then delete the redirect line, set `STANDALONE_RELEASE`, and deploy the site. The website CI check confirms the copy matches the signed release. Until the site deploys, the redirect to the master script stays, so 0.2.0 one-line installs keep their current (warning-laden) behaviour rather than breaking further.

## Installed 1.0 systems

- **LevitateOS 1.0 and AcornOS 1.0:** Recipe is part of the OS. The OS builder keeps staging the sudoers rule for `wheel` (`install-tools.rhai:165`), and nothing here changes the OS images. Recipe is a rootfs tool (`distro/builder/src/pipeline/live_tools.rs:48`, `ToolLayer::Rootfs`), so it is inside `base.tar.zst`. The new Recipe, with the OS-specific `require_privilege` text, reaches 1.0 systems with the next OS release (1.1 / AcornOS serial 2, design 03) through `recab update` or `recupdate apply`. There, `recipe self-update` refuses and names the OS update command, and `recipe runtime sudoers` refuses unless `--force` is given. Nothing to do on 1.0 itself.
- **recab is not in the base.** It is a live-medium tool (`live_tools.rs:47`, `ToolLayer::Overlay`), copied into an A/B system once at install time (`tools/recstrap/src/bin/recsetup/plan.rs:630-636`). An update keeps the 1.0 `recab`. This design changes nothing in recab and needs no new recab: the 1.0 `recab update` applies the new base, and the new Recipe comes with it. The only recab mention here is the text "run `sudo recab update`", which the 1.0 binary already understands.
- **recipe-pm 0.2.0 on other distros:** 0.2.0 has no update command, so it cannot be updated automatically. The route is: run the one-line installer again. It upgrades in place (dnf, apt or apk upgrade the package; the tarball's four-phase install replaces the old files and removes ones that are gone). It also removes the 0.2.0 AppArmor profile when unmodified. The 0.3.0 release notes, the README and the website say this at the top. From the first release with this design on, `recipe self-update` and the `recipe updates` notice carry later releases.
- **Unreleased HEAD layouts** (sudoers in packages, root-run files in the `/usr/local` tarball) were never published, so they need no migration.

## Verification

**Quick CI checks** (tools/recipe CI; each finishes in seconds):

- `installer-classify`: runs `web-install.sh --dry-run` against `os-release` fixtures (`tests/installer/os-release/*.txt`: fedora, ubuntu, alpine, arch, silverblue, bazzite, microos, steamos, nixos) and compares the chosen type and the printed commands with expected files.
- `installer-signature`: the release task, with a throwaway key, builds and signs a release folder on disk. `install.sh --dry-run` is pointed at it (`RECIPE_RELEASE_URL=file://…`, `RECIPE_RELEASE_KEYS`) and must accept it. Then the folder is altered three times (a flipped byte in `SHA256SUMS`, a `.sig` made with another key, an older version's `SHA256SUMS` under the tag) and each run must stop before any install step. This runs the whole script, not a sourced function.
- `tarball-transaction`: as non-root, with `DESTDIR`, the tarball `install.sh` runs (a) into an empty tree, (b) over an earlier install with one target directory made non-writable halfway. (b) must exit 1, leave no `.recipe-new`, keep the old files byte for byte, and `uninstall.sh` must then remove everything. (c) a run with `/usr` non-writable must choose CLI-only and write nothing under `system/`.
- `sudoers-render`: `recipe runtime sudoers wheel` and `sudo` run as root into a scratch root (the runner has sudo). Each written file must pass `visudo -cf` and start with the marker line. Then `--remove` must delete it.
- `shellcheck` on `web-install.sh` and the generated `install.sh`/`uninstall.sh`.
- `self-update-cli`: the real `recipe` binary, non-root, runs `recipe self-update --check` and `--verify` against release folders on disk with a test key (the existing `tests/e2e/` style). The folders cover newer, equal, older, a manifest whose version does not match its package names, `--version V` against a manifest for another version, and a release file of type `void`. Each must give the expected output and exit code. No unit tests: the repository bans them (`AGENTS.md`, Validation).

**Local VM scenarios** (libvirt session domains from cloud images, using testing/install-tests' libvirt helpers). New command `cargo xtask recipe standalone-test <scenario>`, run against a local release folder served over HTTP from the host with a test key:

| Scenario | Proves |
| --- | --- |
| `standalone-fedora44-rpm` | signed install; sudoers question yes; group member installs ripgrep; `runtime sudoers --remove`; member gets the way-forward message |
| `standalone-ubuntu2404-deb` | same with group `sudo`; no rule on a non-tty install |
| `standalone-alpine-apk` | OpenSSL missing → stop with message; after `apk add openssl` → install; doas-only host gets "Ginux runs need root"; then `apk del openssl` and a re-run of the installer upgrades through `recipe self-update --verify`; `apk del recipe-pm` removes the sudoers rule |
| `standalone-silverblue-rpm-ostree` | `rpm-ostree install`, reboot, `sudo recipe runtime fetch`, build works (REC-04); then N-1 → N through `recipe self-update`, which must use `rpm-ostree uninstall recipe-pm --install`, and after the reboot the new version runs |
| `standalone-microos-transactional` | `transactional-update -n pkg install --allow-unsigned-rpm`, reboot, build works; then N-1 → N through `recipe self-update` |
| `standalone-ro-usr-tarball` | Fedora with `/usr` read-only: CLI-only install, host-only recipe works, `runtime status` explains, uninstall leaves nothing (REC-04) |
| `standalone-upgrade-from-0.2.0` | for rpm, deb and tarball: 0.2.0 installed from the real release, then the new installer; the user-namespace notice and the sudoers question appear; AppArmor profile gone; old tarball files gone |
| `standalone-self-update` | N-1 → N via `recipe self-update` on Alpine without OpenSSL (package fetched and checked by Recipe, handed over with `RECIPE_INSTALL_FILE`); `--check` as a user; a replayed older `SHA256SUMS` is refused; a package swapped together with an unsigned `SHA256SUMS` is refused; the `recipe updates` notice appears after `recipe refresh` |
| `standalone-tamper` | a flipped byte in a package, in `SHA256SUMS` or in the release asset `install.sh`: every path refuses, nothing installed; the release asset `install.sh` replaced by one with no check does not change what the website copy runs |

These scenarios also record REC-05's "standalone installs on Fedora 44 and Ubuntu 24.04" result. The release task refuses `--publish` unless `.artifacts/recipe-standalone/<version>/results.json` shows all nine passed for the same recipe commit. Override: `--allow-untested`, recorded in `provenance.json` (**D10**).

## Owner decisions

- **D1 Key for recipe-pm.** Recommended: its own release key (`recipe-2026-12`), created and stored with design 02's tool, with design 02's root key also trusted for recovery. The alternative is to reuse the OS release key, which means one fewer key to guard but a larger blast radius.
- **D2 Where `install.sh` is served from.** Recommended: a copy on the website, written by the release task and deployed at each release, with a website CI check that it matches the signed release. This keeps the pinned key on a different origin from the assets it protects. The alternative is a redirect to `releases/latest/download/install.sh`: simpler, but then a release-asset attacker gets root on every first `curl | sh` install, and REC-03 is fixed only for self-update, upgrades and manual downloads.
- **D3 Sudoers default.** Recommended: ask on the terminal with default no; with no terminal, no rule unless `RECIPE_SUDOERS_GROUP=<group>`; `none` also removes an existing rule. The alternative is default yes with a working opt-out.
- **D4 Image-based hosts.** Recommended: ostree hosts get the RPM through `rpm-ostree install`, MicroOS-family hosts through `transactional-update`, and other read-only-`/usr` hosts the CLI-only tarball. Separately, propose prefix-relative helper paths to Ginux upstream later.
- **D5 Native package signatures (RPM GPG, apk RSA).** Recommended: not now. The signed `SHA256SUMS` covers every asset. Revisit together with D6.
- **D6 Signed dnf, apt and apk repositories.** Recommended: no for now. Updates come through `recipe self-update`.
- **D7 Verifier in `install.sh`.** Recommended: OpenSSL 3, or on an upgrade the installed Recipe's `self-update --verify`. When neither is there (a first install without OpenSSL), stop with install commands and the `RECIPE_INSTALL_UNVERIFIED=1` override. A failed signature has no override. Self-update never needs this override.
- **D8 Expiry on the signed `SHA256SUMS`.** Recommended: none. Refuse downgrades only.
- **D10 Release gate.** Recommended: `release recipe --publish` requires the nine standalone scenarios for the same commit, with `--allow-untested` as the override.
- **D11 Package removal removes the sudoers rule.** Recommended: yes. The RPM, deb, apk, AUR and Void packages get a removal step that deletes `/etc/sudoers.d/recipe-ginux` on full removal, only when it carries Recipe's marker line. The alternative is no maintainer scripts and a documented `sudo recipe runtime sudoers --remove` before removal, which leaves a dangling NOPASSWD rule whenever someone forgets.

Settled by this revision and removed: the old D9 (aarch64). `AGENTS.md:34` already defers other CPU architectures indefinitely, so REC-31 is closed by the clearer installer message alone.

## Dependencies and size

Needs:

- **02-release-key-and-channel-trust**: the key tool (`levitate-release-key`), encrypted key storage, the root key and the multi-line `.sig` rule. Signing waits for it. The rest (installer layout, sudoers verb, text) can be built before it.
- **The REC-05 runtime-verification work** (Recipe runtime topic): the next release also needs the runtime release `recipe-runtime-<key16>` published (`check_runtime_release` fails today), and the public-lifecycle runtime recorded as working.
- **06-repo-licences-and-trademark** and **04-source-and-licence-compliance** touch the same release task (REC-19 third-party notices, licence tag). Their changes merge into the same `recipe_release.rs` edits.

Shares with:

- The Recipe catalog-signing topic (REC-01, REC-02) can use the same key tool and the same verify code as `self-update`.

Unblocks:

- the next recipe-pm release;
- the website's "Install on another Linux" section showing a signed, current release;
- real use of Recipe on image-based distros.

Rough size: **L**.

| Part | Size |
| --- | --- |
| Signing in the release task and `install.sh` verification | M |
| Tarball four-phase install, layout split, CLI-only mode | M |
| Routing for image-based hosts | S |
| `recipe runtime sudoers` and the sudoers question | S |
| `recipe self-update` and the notice | M |
| Text fixes (REC-29) and website | S |
| Quick CI checks | S |
| VM scenarios (nine, new xtask command) | M–L |

## Review response

One reviewer, verdict "accept with changes". Ten points, no uncovered findings.

1. (major) `install.sh` served as a release asset puts the pinned key on the same origin as the assets; a release-asset attacker gets root on first `curl | sh`. **Accepted.** The script is now a static website file, `docs/website/public/recipe/install.sh`, deployed with the separate Cloudflare Pages credential (`docs/website/package.json:13`). The redirect is deleted, a website CI check compares the copy with the signed release, and `RECIPE_VERSION` hands over to an older script only after verifying it (options 9 and 10, section 3, D2).
2. (major) Self-update without OpenSSL sets `RECIPE_INSTALL_UNVERIFIED=1`, and `install.sh` then re-downloads an unsigned package and `SHA256SUMS`. **Accepted.** Self-update now downloads the package itself, checks it against the `SHA256SUMS` it verified with `ring` (already in `tools/recipe/Cargo.lock:1070`), and passes the local file with `RECIPE_INSTALL_FILE` and `RECIPE_INSTALL_SUMS`. It never sets the override. A manual re-run of the installer without OpenSSL verifies through the installed `recipe self-update --verify` (sections 3 and 7).
3. (minor) Upgrading from 0.2.0 silently loses non-root builds. **Accepted.** On layout 1 the installer explains the change and asks the sudoers question as on a fresh install; with no terminal the summary names the command (section 3). The 0.2.0 upgrade scenario checks it.
4. (minor) Self-update has no behaviour for `aur`, `void` and packager builds. **Accepted.** The `-usr` tarball gets `type=packager`. Self-update refuses for `aur`, `void` and `packager` and names the owning package manager (sections 4 and 7).
5. (minor) Upgrades on rpm-ostree and transactional-update hosts are not specified. **Accepted.** Exact first-install and upgrade commands are written down (`rpm-ostree uninstall recipe-pm --install <file>`; `transactional-update -n pkg install --allow-unsigned-rpm <file>`). The host check overrides a forced or passed type `rpm`. The Silverblue scenario gains a self-update upgrade, and a new MicroOS scenario covers the other route (section 3, Verification).
6. (minor) The new `require_privilege` text names a verb that refuses on OS installs. **Accepted.** The way forward is chosen by the release file: the new verb on standalone installs, "add this user to wheel" on OS installs (section 6).
7. (minor) The sudoers rule outlives Recipe. **Accepted.** The rule gets a marker line. `uninstall.sh` and new package removal steps delete it on full removal when the marker is there (sections 4, 5, 6; new D11).
8. (minor) The installer's own allowlist write is not addressed. **Accepted.** `ginux_allowlist` (`web-install.sh:431-454`, `:704`) is deleted. The package tree already has the allowlist (`runtime.rs:657`), and `runtime fetch` adds only missing references (`src/runtime.rs:546-560`). The script only checks the file (section 3).
9. (minor) `recipe-pm.json.sig` is redundant. **Accepted.** Dropped. `SHA256SUMS.sig` is the only signature; `recipe-pm.json` is checked by its hash line (sections 2 and 7).
10. (minor) `--version V` does not check that the manifest is for V. **Accepted.** Self-update requires `manifest.version == V`, every package name in `SHA256SUMS` to contain `-<version>`, and the script's `RELEASE=` line to match (section 7).

Also changed, from the brief's standing facts:

- recab ships outside `base.tar.zst` (`live_tools.rs:47`, overlay only). This design needs no new recab. Recipe is a rootfs tool (`live_tools.rs:48`) and arrives with the base through the 1.0 `recab update` or `recupdate apply` ("Installed 1.0 systems").
- No unit tests. The CI check that sourced the script's verify function is now a run of the whole script against altered release folders. `self-update-unit` became `self-update-cli`, which runs the real binary. The old D9 is removed because `AGENTS.md:34` already settles it.

