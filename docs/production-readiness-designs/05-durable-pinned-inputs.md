# Durable pinned inputs

Findings covered: ACO-05 (high), REC-07 (high), REC-22 (medium), REC-35 (low), REC-40 (low).

## Problem

Every download the builder and Recipe make is pinned by SHA-256. That keeps the bytes honest. It does not keep them available. Upstream deletes or moves files, and today the only copy we control is a cache on the owner's disk.

**Where the pins point today**

| Input | Where pinned | URL kind | Survives upstream change? |
|---|---|---|---|
| AcornOS base, desktop and apps-build locks | `distro/builder/os-recipes/sources/acorn-apk-*.rhai` (209 + desktop + apps-build rows) | Alpine live branch, `dl-cdn.alpinelinux.org/alpine/v3.24/...` (`xtask/src/tasks/apk_lock.rs:17`, `:329-332`) | No. Alpine deletes superseded builds from a branch. |
| AcornOS group pins | `recipes/*.pins`, `[musl apk]` sections (e.g. `recipes/printing.pins:44-47`) | same Alpine URLs, from the locks (`xtask/src/tasks/groups.rs:1623-1700` copies the lock row URL) | No |
| LevitateOS locks and group pins | `levitate-rpm-*.rhai`, `[glibc rpm]` sections | `dl.fedoraproject.org/.../releases/45/` for release builds, Koji for updates (`xtask/src/tasks/base.rs:682-700`, `pinned_url`) | Until Fedora 45 end of life. Then the releases tree moves to the archive host. Koji keeps builds, but whether Fedora prunes old `data/signed/<key>` copies was not checked. |
| Kernel build dependencies | `kernel-deps-lock.rhai:13` and on (347 rows) | `download.rockylinux.org/pub/rocky/10/...`, a path that follows the newest minor | No. It breaks at Rocky 10.3. **Not in the audit.** |
| gxx | `recipes/gxx.rhai:44-57` | `dl.rockylinux.org/pub/rocky/10.2/...` | No. Moves to `/vault/` at 10.3 (REC-35). |
| muse | `recipes/muse.rhai:8`, `:35-36` | Meta lookaside, current version only | No (REC-35). Meta's terms do not let us redistribute it. |
| codecs, steam, antigravity | `codecs.rhai:97-130`, `steam.rhai:86-89`, `antigravity.rhai:82-85` | upstream servers | Mostly (RPM Fusion's frozen `releases/45`, Valve's archive). The open problem is how the pin was made (REC-22), not where it points. |

**How a download is resolved today.** In Recipe, `download()` (`tools/recipe/src/helpers/acquire/download.rs:30-59`) tries the offline cache first (`from_cache`, `:72-109`). It then tries the one pinned URL. A 404 is fatal, and nothing is retried (`retry.rs:6`). The offline cache is a local directory of `sha256/<hex>` files: `$RECIPE_CACHE_DIR`, or `/usr/share/recipe/cache` when it exists (`tools/recipe/src/offline_cache.rs:1-50`). Nothing else exists. There is no mirror list and no second URL. `download_exact` (`download.rs:391-412`) behaves the same way. Group pins go through the same path (`core/executor/private/builtin/fetch.rs:139-176`). The builder first reads its own store `.artifacts/store/sha256/<hex>` (`distro/builder/src/recipe/rootfs_source.rs:229-236`). After that it calls the same `download()` with the lock URL (`os-recipes/locked-preseed.rhai:22-35`, `release-medium.rhai:63-68`).

**What the audit found, and corrections**

- ACO-05 and REC-07 are confirmed. 10 base-lock URLs and 13 pin URLs answered 404 on 2026-12-07. `xlibre.rhai:44` and every group's `steps.download` text (e.g. `printing.rhai:29`) promise "the install medium's cache or the distribution's mirror". Nothing else is behind that promise.
- **Correction (the files are not lost yet).** On 2026-12-07 the owner's builder store held every AcornOS lock file: base 208/208 digests, desktop 756/756, apps-build 281/281. The LevitateOS locks are complete too: 204/204, 747/747, 137/137. Of the 1,661 distinct pin digests, 1,542 are in the store. All 119 missing ones are Fedora files (82 `dl.fedoraproject.org`, 37 Koji: i686 and desktop-runtime). Those URLs still work. So the 23 dead Alpine files can be recovered today, but only from one unbacked-up directory on one machine. The release parts (`parts-*.tar.zst` in `LevitateOS/releases`) hold the default set's share as a second copy. The kernel-deps lock is 0/347 in the store.
- **Correction (the impact on installed AcornOS 1.0 has a manual remedy).** Every AcornOS system group is in the default set (`distro/variants/acorn/distro.toml:179-186`). So every musl pin is in 1.0's signed parts. `recupdate fetch-parts` (`tools/recupdate/src/parts.rs:1-30`) can unpack them into a cache directory. The audit names this. It is not documented for users, and it has not been run on an installed system.
- REC-22 is confirmed for codecs (`codecs.rhai:17-23`: "signed with RPM Fusion's key ... that signature was not checked"), steam (`steam.rhai:10-14`) and antigravity (`antigravity.rhai:8-9`). muse is *not* trust on first use: its digest comes from Meta's release manifest (`muse.rhai:3`).
- REC-35 is partly confirmed. muse and gxx are the only catalog recipes affected, but the kernel-deps lock has the same flaw at builder level (see the table).
- REC-40 is confirmed. `recipes/generators/desktop-runtime-pins.py:53` hard-codes `KEY = "/home/vince/Projects/LevitateOS/distro/..."`. That path does not exist in a standalone clone of the public recipes repo. `:55` (`CACHE`) and `:278` (`rpmdb`) write into the checkout. `git status` in `recipes/` shows `?? rpmdb/` (248K) and `?? rpms/` (57M). The recipes repo has no `.gitignore`.

## Constraints and prior decisions

- Pins stay SHA-256. A mirror adds no trust. It must not become a trust root, and no signature on the mirror is needed: the digest comes from the signed release recipes on a release system, or from the catalog (REC-01 covers the catalog).
- Recipe is the package manager. The fix lives in Recipe's own download path and the builder that uses it. No new package manager, no Flatpak.
- No AI anywhere in this. Error text gives facts and the way forward. A user may hand that text to their own agent.
- Recipe's format is unreleased in the backwards-compat sense: no dual URL forms, no version switch. This design needs **no format change**.
- Some pinned inputs are never ours to redistribute: codecs (patents, `codecs.rhai:21-23`), steam (`steam.rhai:13-14`), antigravity, muse, and the AI-tool recipes. The mirror must never hold them.
- Mirroring GPL binaries makes the project their distributor. The project already distributes the same binaries in ISOs and parts, so the source obligation is the same one (B5, ACO-06). The mirror is a natural place for those sources too, but that belongs to the source-offer topic.
- CI does quick checks only. A daily scheduled check is allowed. Uploads and product builds run locally.
- Installed 1.0 systems exist. Their Recipe binary and release recipes are frozen until an update.
- Gates always have an override.

## Options considered

1. **Put the mirror URL in every pin line** (the audit's "list the mirror first in the pins"). Rejected. It changes the pins format and both generators. It does nothing for installed 1.0 systems or for old locks. It also writes one hosting choice into thousands of lines.
2. **Rewrite lock URLs to Alpine's archive or a third-party mirror.** Rejected. Alpine keeps no archive of superseded builds on a branch, and a third-party mirror is not under project control.
3. **Back up the builder store privately.** Needed as a step, but it does not help users. A user reinstalling `printing` cannot reach the owner's disk.
4. **Fallback URLs per source (`urls: [...]`).** Rejected. It is a format change, and it only helps where upstream keeps a second copy (Rocky vault). muse has none. The mirror covers the cases where a copy can exist.
5. **Recommended: a content-addressed project mirror that Recipe consults by digest after the pinned URL fails.** The URL is `<mirror>/sha256-<first two hex digits>/<hex>`. The file name is the digest, as in the offline cache and the builder store. Pins stay as they are. Every existing pin, old ones included, gains the fallback once the files are uploaded.

## Design

### A. The mirror

- **Layout:** `https://github.com/LevitateOS/mirror/releases/download/sha256-<first two hex digits>/<lowercase hex>`, one immutable asset per file, no index, no other paths. A GitHub release holds at most 1,000 assets, so the files are spread over 256 releases, `sha256-00` to `sha256-ff`, by the first two hex digits of the digest. The asset name is the digest, the same name the offline cache (`offline_cache.rs:4-6`) and the builder store (`rootfs_source.rs:229-236`) use. Uploading is a copy of store files.
- **Hosting (D1, settled 2026-12-07):** GitHub release assets in a new public repository `LevitateOS/mirror`, in the LevitateOS org. No R2. The source store of topic 04 (`LevitateOS/sources`) is in the same org and is uploaded the same way. GitHub release downloads redirect from `github.com` to `release-assets.githubusercontent.com` (older assets: `objects.githubusercontent.com`). Recipe's client refuses redirects to undeclared hosts (`inputs/network.rs:1-6`, `helpers/acquire/net.rs:10-15`), so the mirror grant carries these asset hosts too (section B). The builder already grants the same three hosts for GitHub assets (`os-recipes/release-medium.rhai:29`, `prebuilt-fetch.rhai:15`).
- **What goes in:** every file whose digest appears in
  1. any `distro/builder/os-recipes/sources/*-lock.rhai` (all seven locks, the `apk_tools()` row included);
  2. any `recipes/*.pins` line, in every section;
  3. the `url` SOURCES of the recipes on an explicit allow list (D3), initially `gxx` and the free CLI tools fetched from GitHub releases.

  Nothing else goes in, even when its licence looks free: codecs is GPL but patent-encumbered. The list lives in a new `distro/mirror.toml`:

  ```toml
  # Files the project mirror holds besides every lock and pins file.
  # Never add codecs, steam, antigravity, muse or the AI tools: their terms
  # (or patents) do not let LevitateOS redistribute them.
  [sources]
  allow = ["gxx", "bat", "fd", "eza", "ripgrep", ...]
  ```
- **Retention:** nothing is ever deleted (D10). Content addressing removes duplicates across relocks. Today's set is about 3.4 GiB (`du` of the store). It grows only by the files each relock changes.
- **Privacy:** GitHub sees which digests a machine fetches, and only when upstream failed. The project keeps no download logs of its own.

### B. Recipe consults the mirror

New module `tools/recipe/src/mirrors.rs`, shaped like `offline_cache.rs`:

- `DEFAULT = ["https://github.com/LevitateOS/mirror/releases/download"]`, built in. A mirror URL is `<base>/sha256-<first two hex digits>/<hex>`. `RECIPE_MIRRORS` overrides it: space-separated `https://` base URLs in the same layout, at most 2 (`MAX_MIRRORS = 2`), and an empty value turns the mirror off. A base on `github.com` brings its two asset hosts (`MIRROR_ASSET_HOSTS = ["release-assets.githubusercontent.com", "objects.githubusercontent.com"]`), and Recipe follows a mirror request's redirect only to those hosts. A longer list is refused with a message that names the limit. The coordinator reads it once and puts the list in the worker request, as it does for the offline cache (`offline_cache::set_worker`, `:55-59`).
- **Network grant, kept out of the identity.** The mirror list is **not** added to `network_hosts`. That field is hashed into the retained-state identity of host and Ginux runs (`retained.rs:244`, `:288`, `:310`) and capped at 8 hosts (`options.rs:125`, `domain.rs:200`). Adding the mirror there would re-key every saved result and every builder part, make the identity depend on `RECIPE_MIRRORS`, and break a recipe that already declares 8 hosts. Instead:
  - `ExecutionOptions` gains a field `mirrors: Vec<String>`. The destructure in `retained.rs:236-259` lists it as `mirrors: _`, with the comment "the digest pins the bytes; where they came from does not change what the saved files mean". The identity is unchanged, and no prebuilt key misses.
  - `needs/contract.rs:111` (`outbound_ports`) stays derived from `network_hosts` alone, so the Ginux contract and its digest do not change either.
  - Only `NetworkPolicy::resolve` (`inputs/network.rs:25`) reads `mirrors`, and only when `network_hosts` is non-empty. It resolves each mirror host, and the asset hosts of a `github.com` mirror, on port 443 into **their own slots**, outside the 8 slots of the recipe's grants: at most `MAX_MIRROR_ENDPOINTS = MAX_MIRRORS + 2`, because the asset hosts are shared. The mirror's addresses go into the endpoint list, its `/etc/hosts` lines (Ginux runs) and the outbound port list that `inputs/config.rs:131-141` renders. The caps there and in `worker/records.rs:190` (`check_network`) become `MAX_NETWORK_ENDPOINTS + MAX_MIRROR_ENDPOINTS`. The `MAX_NETWORK_ENDPOINTS` checks on `NEEDS.network` (`needs.rs:194`, `options.rs:125`) stay as they are.
  - The narrowing check ("caller cannot widen NEEDS.network", `needs.rs:308-323`) never sees the mirror, because the mirror is not in `network_hosts`. The mirror endpoint belongs to Recipe, like the offline cache. A recipe with no network need gets no mirror endpoint and stays offline.
- **Unresolvable hosts (a code change).** Today `NetworkPolicy::resolve` drops a host it cannot resolve only when an offline cache is configured. Otherwise the whole run fails before any download (`inputs/network.rs:63-73`). That would break two cases: a mirror outage would stop every networked recipe, and a retired upstream domain (NXDOMAIN) would fail at resolve and never reach the mirror. The new rule:
  - an unresolvable **mirror** host is always dropped, with one diag line (`recipe: mirror <host> is not available (<error>); downloads use upstream only`);
  - an unresolvable **declared** host is dropped, with the existing diag line, when an offline cache **or at least one resolvable mirror** is configured. A download from that host then fails at once with "host not granted", and that failure falls over to the mirror (see the triggers below);
  - with neither a cache nor a mirror, an unresolvable declared host fails the run as today.
- **Order** in `download()` and `download_exact()` (D2): offline cache, then the pinned URL (with today's retries), then each mirror's `<base>/sha256-<first two hex digits>/<hex>`. Each mirror attempt uses the same staged write and SHA-256 check (`download.rs:72-109` and `save_response`), and the same retry rule for transient failures (`retry.rs`). Wrong bytes from a mirror are discarded, and the next mirror is tried.
- **What sends a download to the mirror.** Today `retry.rs:1-10` treats a 404, a wrong checksum, a refused host and a size limit all as a fatal answer. `retrying` will return a classified failure, so `download()` can tell these apart:
  - *falls over:* any HTTP 4xx or 5xx answer after the retries; a connection, TLS or name failure after the retries; a declared host dropped as unresolvable (above); a redirect refused because it leads to an undeclared host (upstream moved the file); a SHA-256 or length mismatch of the bytes upstream served (upstream replaced the file under the same URL).
  - *does not fall over:* an interrupt or cancellation; a local write or disk error; the size cap of the run; a URL whose own host is not in the recipe's grant (a recipe error, not rot). These end the run as today.
  The failure text names each attempt with the reason above, so the text, the triggers and the e2e cases match.
- **`download_exact_scoped` gets no mirror.** It is the third download path (`download.rs:415-432`). Only the builder's `prebuilt-fetch.rhai` uses it, for the project's own prebuilt artifacts in `LevitateOS/prebuilt`, and it restricts URLs to prefixes on purpose. Those artifacts are not pinned inputs and do not go in the mirror. A comment above the function says so, so nobody adds the mirror by accident.
- **Output.** On a mirror hit, Recipe prints one `detail` line, the way the cache hit does at `:103-106`:
  `printing: avahi-0.9_rc4-r0.apk from the LevitateOS mirror (dl-cdn.alpinelinux.org answered 404)`.
- **Failure text** when every source fails (facts, then the way forward):

  ```
  downloading the pinned package avahi failed.
  Tried: https://dl-cdn.alpinelinux.org/.../avahi-0.9_rc4-r0.apk -> 404 Not Found
         https://github.com/LevitateOS/mirror/releases/download/sha256-bc/bc6f92... -> 404 Not Found
  The file with SHA-256 bc6f92... is no longer served by its upstream, and the
  LevitateOS mirror does not hold it. The way forward: `recipe refresh` and try
  again (a newer recipe may pin a current build); on a system release, the next
  release re-pins its groups; or put the file in a folder as sha256/bc6f92... and
  run with RECIPE_CACHE_DIR=<folder>. Report it at <issue tracker> with this text.
  ```

  For a recipe whose files are not mirrored (muse), the same text applies. The "mirror does not hold it" line is still true.
- Git sources are unchanged. The mirror holds files only.
- Standalone Recipe on Fedora or Ubuntu uses the same default (D8). The mirror is public and content-addressed, so it reveals nothing that is not in the catalog.

### C. The builder

There are no builder code changes for the fallback. The builder's recipes call Recipe's `download()` after the store miss, so `locked-preseed.rhai`, `linux-deps.rhai` and `release-medium.rhai` gain the mirror automatically. The lock recipes declare `NEEDS.network`, so they get the mirror grant. Because the mirror stays out of the retained-state identity (section B), every existing part and prebuilt key stays valid.

Two small text changes:
- `locked-preseed.rhai:22-27` and `linux-deps.rhai:24-25`: the "the lock may need refreshing" hint becomes "neither upstream nor the mirror has it; run `cargo xtask mirror fetch` to check, or relock".
- `cargo xtask base kernel-deps` pins the minor-version path (`pub/rocky/10.2/`), not the moving `pub/rocky/10/`. The mirror covers it either way. A fixed path at least fails on a clear date, not silently on a resolver change.

### D. `cargo xtask mirror`

A new `xtask/src/tasks/mirror.rs` with three subcommands. All run unprivileged.

- **`mirror check [--repo PATH] [--upstream]`** collects the digest set (section A) and sends a HEAD for each `<mirror>/sha256-<first two hex digits>/<hex>`, 16 in parallel (about a minute for ~3,500 files). It prints `[missing] <name> <hex> <upstream URL>` per gap and exits 1 if any is missing. With `--upstream` it also sends a HEAD for each pinned URL and prints `[gone upstream] ...` as information. That is a failure only when the mirror lacks the file too. This is the pin-liveness check REC-43 asks for, with the right severity.
- **`mirror sync`** does the same collection. For each digest the mirror lacks, it takes the file from the first source that has it: the builder store, then the pinned URL, then the parts of published releases (`gh release download` of `parts-*.tar.zst`, unpacked to a temp dir). It checks the SHA-256, stages the file under `.artifacts/mirror-out/sha256/<hex>`, creates the release `sha256-<first two hex digits>` in `LevitateOS/mirror` if it is missing, and uploads the file there as an asset named by its digest with `gh release upload` (never `--clobber`). An asset that already exists is skipped, so nothing is ever overwritten. The upload uses a token with release write access to `LevitateOS/mirror`, like `release publish` for `LevitateOS/releases`. A digest no source has is printed as `[lost] ...`, and sync exits 1. For such a file, the remedy is a relock.
- **`mirror fetch --repo PATH`** fills `PATH/.artifacts/store/sha256` from the mirror for that tree's locks and pins. This is how an old release is rebuilt: check out the release's commit in a worktree, run `mirror fetch --repo <worktree>` from HEAD, then build in the worktree. The 1.0-era Recipe in that tree reads the store first and never needs the dead URLs. **When this note was written there was no 1.0 tag.** The repository had only `v.0.1.0-alpha` and an archive tag. `docs/release-readiness.md:5` names `6df2b7fb` as the commit that passed every scenario, but `recupdate fetch-parts` (7c23e7ce, 13:15) landed after it and before the 18:28 publish, so 1.0 was built from a later, unrecorded commit. The published `release.json` records only `recipes.revision` (`release.rs:514`). So the owner found and tagged the two 1.0 build commits as `levitateos-1.0` and `acornos-1.0` (D12, done before 2026-12-07), and `release publish` from now on records the superproject commit in the manifest next to `recipes.revision` and pushes a tag `<os>-<serial>`. `mirror fetch` takes any path, so it works on an untagged worktree too.

Hooks into existing commands:
- `base lock` and `base groups` end with one line: `N new files are not in the mirror yet; run cargo xtask mirror sync`. They print it and do not fail.
- `release publish` (`xtask/src/tasks/release.rs:165`) runs `mirror check` for the tree being released and refuses to publish while files are missing (D5). The message says to run `cargo xtask mirror sync`. The override is `--skip-mirror-check`, and it prints a warning saying that users may later be unable to reinstall groups.

### E. Daily check (D4)

`.github/workflows/mirror.yml` in the superproject: `schedule: daily` plus `workflow_dispatch`, never on push. It runs `cargo xtask mirror check --upstream`. It needs no secrets: HEAD requests only, and it does not build the product. The checkout is `submodules: recursive`, like `ci.yml:80`: the locks live in the `distro/builder` submodule, the pins in `recipes`, and the xtask workspace includes submodule members. Expected wall time: about 1 minute of HEAD requests plus the xtask build, about 3 to 5 minutes with the same Rust cache the quick-check job uses, up to 10 minutes cold. That is fine for a daily job that never runs on push. A red run means a pinned file is in neither place. The owner runs `mirror sync` locally. The recipes repo's `index.yml` stays as it is (REC-43's pinning of the checker belongs to the CI topic).

### F. Trust-on-first-use pins (REC-22)

New `recipes/generators/check-upstream-signatures.py` (stdlib Python, `-I`, like the existing generator). The public keys are vendored in `recipes/generators/keys/`. For each recipe in its table it downloads the pinned file to a temp dir, checks the digest, then checks upstream's signature chain:

| Recipe | Chain checked | Key |
|---|---|---|
| codecs (4 RPM Fusion RPMs) | `rpmkeys --checksig` with a temp rpmdb | RPM Fusion free Fedora 45 key (`d651ff2e`) |
| codecs (numactl-libs) | `rpmkeys --checksig` | Fedora 45 primary key (same file as `desktop-runtime`) |
| steam | `gpgv` on `dists/stable/InRelease`, then the SHA-256 of `steam_1.0.0.87.tar.gz` from whichever index that signed file covers and that lists the tarball, compared with the pin | Valve's archive key |
| antigravity | see D6 | Google's repository key, if used |

For steam, `steam.rhai:10-14` says only that Valve publishes the checksum "in its signed apt Release files". Before writing the checker, the implementer reads `repo.steampowered.com/steam/dists/stable/` and finds which index under InRelease names the tarball (a `Sources` index, a `Packages` index, or the Release file itself). The chain is then InRelease, that index, the tarball. If no signed file lists the tarball, steam stays trust on first use and says so in ABOUT, like antigravity below.

The person changing one of these pins runs it, and the comment block above the pin then says "signature checked with <key> on <date>" in place of "trust on first use". The daily workflow (E) does not run it, because it downloads ~220 MB. It runs locally before a release, next to `mirror check`.

For antigravity, Google publishes no checksum for the tarball. If Google's signed package repository carries the same build (D6), the recipe switches its SOURCES to that package, and the chain is checked like steam's. If not, the pin stays trust on first use, and the recipe's ABOUT says so in plain words ("Google publishes no checksum; the digest is from our own download on 2026-11-13"). The source-trust warnings of REC-23 can then show it.

### G. Retired upstream versions (REC-35)

- **gxx:** covered by the mirror (Rocky RPMs are GPL; `gxx` is on the allow list). No recipe change is needed.
- **muse:** deferred, and stays deferred. Meta's terms forbid mirroring, and Meta serves only the current version (`muse.rhai:8`). Mitigation: the daily check reports `[gone upstream] muse` on the day Meta retires the build, and the user-facing failure text (section B) says what happened and that `recipe refresh` brings the re-pinned recipe. Re-pinning is a one-line change by the maintainer (version, URL, manifest digest).
- **kernel-deps lock:** covered by the mirror plus the fixed minor path (section C).

### H. The pin generator (REC-40)

`recipes/generators/desktop-runtime-pins.py`:
- `KEY` becomes `HERE/keys/RPM-GPG-KEY-fedora-45-primary`. The public key file is copied into the recipes repo, so a standalone clone works. `--key PATH` overrides it.
- `CACHE` defaults to `$XDG_CACHE_HOME/levitate-pins/rpms` (or `~/.cache/...`). `--cache DIR` overrides it.
- The rpmdb used by `check_signatures` (`:277-285`) goes into `tempfile.TemporaryDirectory()` and is removed after the check.
- `recipes/.gitignore` gets `rpms/` and `rpmdb/`, so an old run cannot leave files to commit.
- The untracked `recipes/rpms/` and `recipes/rpmdb/` in the owner's checkout are regenerable caches. The implementer deletes them with the owner's OK.

## Changes by component

| Where | Change |
|---|---|
| `tools/recipe/src/mirrors.rs` (new) | Default list (`LevitateOS/mirror` on GitHub), URL layout `sha256-<hh>/<hex>`, GitHub asset hosts, `RECIPE_MIRRORS`, worker setter and getter. |
| `tools/recipe/src/helpers/acquire/download.rs`, `retry.rs` | `download` and `download_exact`: try the mirrors after a falling-over failure, collect the attempts, write the new failure text, print the hit detail line. `retrying` returns a classified failure. `download_exact_scoped`: comment only (no mirror). |
| `tools/recipe/src/options.rs`, `retained.rs` | `ExecutionOptions.mirrors`, classified `mirrors: _` (not identity). |
| `tools/recipe/src/inputs/network.rs`, `inputs/config.rs`, `domain.rs`, `helpers/acquire/net.rs` | `resolve` adds mirror slots (mirror hosts plus the GitHub asset hosts) outside the 8 grant slots; drops unresolvable mirror hosts always, and declared hosts when a cache or mirror exists. A mirror request may redirect only to its asset hosts. `MAX_MIRRORS = 2`, `MAX_MIRROR_ENDPOINTS = 4`. |
| `tools/recipe/src/worker/records.rs` | Worker request carries the mirror list (`deny_unknown_fields` struct gains one field). `check_network` cap becomes `MAX_NETWORK_ENDPOINTS + MAX_MIRROR_ENDPOINTS`. |
| `xtask/src/tasks/release.rs` (also) | Manifest records the superproject commit; publish pushes tag `<os>-<serial>`. |
| `tools/recipe/docs/recipe-format.md` §2.4/2.7, `REQUIREMENTS.md` | Document the order: cache, URL, mirror. |
| `recipes/*.rhai` group recipes | `steps.download` text: "...from the install medium's cache, the distribution's mirror, or the LevitateOS mirror". This is a mechanical edit of every group. |
| `recipes/codecs.rhai`, `steam.rhai`, `antigravity.rhai` | Provenance comment updated after the signature check; antigravity per D6. |
| `recipes/generators/check-upstream-signatures.py`, `generators/keys/` (new) | Section F. |
| `recipes/generators/desktop-runtime-pins.py`, `recipes/.gitignore` | Section H. |
| `distro/mirror.toml` (new) | SOURCES allow list. |
| `xtask/src/tasks/mirror.rs` (new), `xtask/src/cli.rs` | `mirror check / sync / fetch`; `sync` uploads with `gh release upload` to `LevitateOS/mirror`. |
| `LevitateOS/mirror` repo (new) | README with the retention rule and the layout; releases `sha256-00` to `sha256-ff`. |
| `xtask/src/tasks/release.rs` | `publish` gate plus `--skip-mirror-check`. |
| `xtask/src/tasks/apk_lock.rs`, `groups.rs`, base kernel-deps | Closing "not in the mirror yet" line. kernel-deps pins the minor path. |
| `distro/builder/os-recipes/locked-preseed.rhai`, `linux-deps.rhai` | Failure hint text. |
| `.github/workflows/mirror.yml` (new) | Daily `mirror check --upstream`. |
| `docs/release-engineering.md` | New section: the mirror, what it holds, the publish gate. |
| Website release notes for LevitateOS 1.0 and AcornOS 1.0, plus `docs/release-readiness.md` | Known issue and the 1.0 commands (below). |

## Installed 1.0 systems

The 1.0 Recipe has no mirror fallback, and 1.0's release recipes carry the old URLs (`sources.rs:20-26`: system groups come only from the release copy). Two steps reach these systems.

**Now, with no update (documented workaround).** Every system group's pins are in the signed parts of the release the machine runs. As root:

```sh
recupdate fetch-parts --list            # shows each category part and its size
RECUPDATE_RECIPE_CACHE_DIR=/var/cache/recipe-parts recupdate fetch-parts --categories <category>
RECIPE_CACHE_DIR=/var/cache/recipe-parts recipe --system install printing
rm -rf /var/cache/recipe-parts           # the cache is not needed afterwards
```

`--list` and `--categories` are in the 1.0 recupdate (`parts.rs` has one commit, 7c23e7ce, before the publish). Fetching only the category that holds the group keeps the download to that part, not every part of the release. The note maps each group to its category. `fetch-parts` checks the release signature and each part's hash. Recipe checks each file by its pin. `/var` is used because `/usr` is read-only on A/B installs. The unpacked files take their modes from the tar headers (`parts.rs:330`). Recipe's unprivileged worker can read only world-readable files (`offline_cache.rs:14-16`), so scenario 4 checks that the files and folders are readable (0644 and 0755 as the builder writes them) and records the space used. If they are not, the note adds `chmod -R a+rX /var/cache/recipe-parts`. The GUI's pkexec path does not pass the variable, so the workaround is CLI only. That is stated in the note. AcornOS: this covers every system group (`distro.toml:179-186`). LevitateOS: it covers the default set. Its other Fedora pins (lib32, steam's seeds) still resolve upstream today. The commands go on both 1.0 release pages as a known issue, and into `docs/release-readiness.md`. They are checked in a VM first (Verification).

**Next release (the fix).** The new Recipe, with the mirror list built in, is part of the base: `install-tools.rhai` installs `recipe` and `recupdate` into the base tree, and `apply-release` replaces the whole base (`release_route.rs:1-23`). It reaches mutable installs through `recupdate apply` and A/B installs through `recab update` (`docs/release-engineering.md` §6). That path is unproven for AcornOS (OS-13, ACO-07). Until the update topic proves it, the documented route is a reinstall from the new ISO, keeping `/home`. After the update, every group, the 1.0-era pins included, falls back to the mirror with no user action.

**recab is not part of this fix.** recab is copied from the live medium at install time and is not in `base.tar.zst` (README, cross-cutting review point). An update keeps the 1.0 recab binary. That does not matter here: this design changes no recab code. The 1.0 recab drives the update as it is (`recab/src/update.rs:1-20`): `recupdate fetch`, `recab copy`, then `recipe --system apply-release`, then the boot files. The new Recipe lands in the other root as a base file. If topic 03 or 14 later ships recab in the base, nothing here changes.

**The update itself runs the 1.0 Recipe.** Step 3 of `recab update` (`update.rs:375-379`) and `recupdate apply` run the Recipe of the *booted* root, which is 1.0 and has no mirror. Step 3 of `apply-release` reinstalls every group whose recipe changed, from the new release's pins (`release_route.rs:13-23`). Those pins are fresh at release time, so an update soon after a release works. A 1.0 system that updates late, after upstream dropped some of the new release's files, fails at step 3. Nothing touches the booted root then (`update.rs:18-20`). The mirror cannot help a 1.0 Recipe, so the release note carries this remedy, as root (the folder name is the serial `recupdate fetch` printed):

```sh
# the new release's parts go next to the release.json recupdate fetch already wrote
gh release download <os>-<serial> -R LevitateOS/releases -p 'parts-*.tar.zst' -D /var/cache/recupdate/<serial>
RECUPDATE_RECIPE_CACHE_DIR=/var/cache/recipe-parts recupdate fetch-parts --from /var/cache/recupdate/<serial>
RECIPE_CACHE_DIR=/var/cache/recipe-parts recab update      # or recupdate apply on a mutable install
rm -rf /var/cache/recipe-parts
```

`--from` reads `release.json`, `release.json.sig` and the parts from that folder with the same signature check (`main.rs:47-50`; `fetch.rs:100-101` writes both files). `recab update` does not clear the environment, so `RECIPE_CACHE_DIR` reaches `recipe` (no `env_clear` in `update.rs`). A non-default group outside the parts still needs its upstream. Once a system runs a release with the mirror Recipe, later updates fall back by themselves. The mirror must still hold every file the new release pins before it ships (the publish gate, section D), so that systems on that release can reinstall later.

**Rebuilding 1.0 from the repo** works through `mirror fetch --repo <1.0 worktree>` (section D).

## Verification

Write everything first, then verify it all together.

1. **Recipe e2e** (new `tools/recipe/tests/e2e/mirror.rs` in Recipe's existing end-to-end acceptance suite, which runs the real `recipe` binary against a local HTTP server on loopback; no unit tests):
   - pin URL 404, mirror holds the file: install succeeds, and the detail line names the mirror;
   - upstream serves changed bytes under the pinned URL: falls over, install succeeds from the mirror;
   - upstream host does not resolve, no offline cache, mirror holds the file: install succeeds (fail-before: today the run fails at resolve);
   - mirror host does not resolve, upstream works: install succeeds with the diag line;
   - first mirror serves wrong bytes: rejected, second mirror used;
   - URL and all mirrors fail: the error lists every attempt and the way forward;
   - an interrupt during the upstream download: no mirror request is made;
   - `RECIPE_MIRRORS=""`: no mirror request is made; three mirrors: refused with the limit;
   - a recipe with no `NEEDS.network`: no mirror endpoint in its grant (check the worker request);
   - a recipe that declares 8 hosts: still runs, with the mirror in its own slot;
   - identity: run a recipe, then run it again with a different `RECIPE_MIRRORS`. The second run reuses the saved result (same retained-state key).
2. **`cargo xtask mirror sync`, then `mirror check --upstream`** on the current tree. Expected: exit 0, and `[gone upstream]` lines for the 23 known-dead Alpine URLs with no `[missing]`. Fail-before: `mirror check` before the first sync exits 1 and lists every digest.
3. **New VM scenario `group-mirror-fallback`** (testing/install-tests, a new `ScenarioId` in `distro/contract/src/registry.rs:119`), on installed AcornOS and LevitateOS built from HEAD. It copies `printing.rhai` and `printing.pins` into a local recipe folder, rewrites every pin URL to a path the real upstream answers 404 for (digests kept), and runs `recipe --system install printing`. It passes when the install succeeds and every package came from the mirror.
4. **New VM scenario `release-1.0-cache-workaround`**, on an AcornOS 1.0 install from the published 1.0 ISO, as a libvirt session domain. Fail-before: `recipe --system remove printing && recipe --system install printing` fails on a 404. Then the documented commands succeed. The scenario also checks that every unpacked file is world-readable, records the space the one category used, and checks that `/var/cache/recipe-parts` is gone after the `rm`.
4b. **Late update from 1.0**, the same 1.0 VM, using the local signed channel the existing 1.0-to-1.1 update scenario already serves. The served release changes the `printing` recipe, and one of its pin URLs points to a path that answers 404. Fail-before: `recab update` stops at step 3 and the booted root is unchanged. Then the D13 commands (with the parts taken from the host) succeed and the other root boots with the new Recipe.
4c. **Builder identity:** the first local `cargo xtask build` after the Recipe change reuses the existing prebuilt key and part of everything whose recipe text this topic did not change. The changed texts rebuild: the builder's `locked-preseed`, `linux-deps` and `kernel-deps-lock`, and the `steps.download` text of the groups, which changes every group's recipe digest, so every system reinstalls every group at its next `apply-release`. That cost is accepted: the 1.1 relocks change the groups anyway. This runs in the one verification round, not as a separate build.
5. **Signature check:** `python3 -I recipes/generators/check-upstream-signatures.py` passes for codecs and steam. Damaging one byte of a downloaded file makes it fail.
6. **REC-40:** a fresh `git clone` of LevitateOS/recipes into a temp dir. `python3 -I generators/desktop-runtime-pins.py --check` runs, and `git status` stays clean.
7. **Release gate:** `release publish --dry-run` (or the equivalent) with one digest deleted from the mirror's view refuses and names it. `--skip-mirror-check` passes with the warning.

## Owner decisions

- **D1. Where the mirror lives.** R2 behind `mirror.levitateos.org`, or GitHub releases in a new `LevitateOS/mirror` repo (256 releases `sha256-00`…`sha256-ff`, assets named by digest, because a release holds at most 1,000 assets). The designer recommended R2. **Settled 2026-12-07: GitHub release assets in `LevitateOS/mirror`, no R2,** the same host as topic 04's source store. It is free and already scripted (`gh`). Its download URLs redirect to the asset hosts, which the mirror grant carries (section B). The mirror URL is built into Recipe, so moving it later means a Recipe release.
- **D2. Mirror before or after upstream.** **Recommended: after.** Upstream carries the bandwidth, and the mirror is used only when upstream fails. A 404 is fatal without retries, so the fallback is immediate.
- **D3. Which catalog SOURCES the mirror holds.** **Recommended: an explicit allow list in `distro/mirror.toml`**, starting with gxx and the free CLI tools, and never codecs, steam, antigravity, muse or the AI tools. A licence-based rule would wrongly pick up codecs.
- **D4. Daily scheduled check in the superproject CI.** **Recommended: yes.** HEAD requests only, about a minute, never on push.
- **D5. `release publish` refuses while the mirror is incomplete.** **Recommended: yes**, with `--skip-mirror-check`.
- **D6. Antigravity.** **Recommended:** check whether Google's signed package repository carries the same build. If it does, switch the recipe to that package and check the chain. If it does not, keep trust on first use and say so in ABOUT.
- **D7. muse.** **Recommended: accept** that it breaks when Meta retires a version. Rely on the daily `[gone upstream]` report and a quick re-pin. Mirroring is not allowed.
- **D8. Standalone Recipe on other distros uses the LevitateOS mirror by default.** **Recommended: yes.**
- **D9. Publish the 1.0 workaround now**, before the fixed release. **Recommended: yes, once scenario 4 passes.**
- **D10. Mirror retention.** **Recommended: never delete.**
- **D11. Back up the builder store now.** It is the only full copy of the dead Alpine files. **Recommended: run the first `mirror sync` as soon as D1 is answered.** Until then, copy `.artifacts/store/sha256` to a second disk. The owner made the copy before 2026-12-07; the first `mirror sync` to `LevitateOS/mirror` is work.
- **D12. Tag the 1.0 build commits.** The manifest does not record the superproject commit. **Recommended: yes. Done by the owner before 2026-12-07.** The owner identifies the commits `levitateos-1` and `acornos-1` were built from (after 7c23e7ce, before the 18:28 publish on 2026-11-18; the build log or the `recipes.revision` in each published `release.json` narrows it) and pushes tags `levitateos-1.0` and `acornos-1.0`. From the next release, `release publish` records the commit and tags it itself.
- **D13. Publish the late-update remedy** (fetch the new release's parts, then `RECIPE_CACHE_DIR=… recab update`) in the next release's notes for 1.0 systems. **Recommended: yes**, checked in the same VM round as scenario 4.

## Dependencies and size

- **Needs:** the `LevitateOS/mirror` repository and a token with release write access to it. For the "next release" half, the update-path topics (OS-13, prove AcornOS updates; release pipeline hardening).
- **Unblocks:** the AcornOS v3.25 rebase (ACO-04, audit step 6 before step 10), so the new pins never rot. It also unblocks the release-cadence work (REC-08), the pin-liveness half of REC-43, and the source-offer and licence topic (B5, ACO-06, topic 04), whose source store `LevitateOS/sources` sits beside this mirror in the same org, as GitHub release assets.
- **Related:** catalog signing (REC-01/02) secures the digests the mirror is checked against. Source trust warnings (REC-23) display the trust-on-first-use status from F.
- **Size: L.** Recipe change S–M, `xtask mirror` M, signature checker and recipe provenance S–M, generator fix S, scenarios and docs M. The first sync is a one-off upload of about 3.5 GiB.

## Review response

- (major) Mirror added to `network_hosts` re-keys every saved result and hits the 8-host cap: **accepted.** Confirmed at `retained.rs:244`, `:288`, `:310`, `options.rs:125`, `domain.rs:200`. The mirror is now a separate `ExecutionOptions.mirrors` field marked `mirrors: _` (not identity), merged only into `NetworkPolicy` with its own slots (`MAX_MIRRORS = 2`); contract digest unchanged; e2e identity case and builder-key check added (section B, Verification 1, 4c).
- (major) Unresolvable hosts are dropped only when an offline cache exists, so a mirror outage or a retired upstream domain fails the run: **accepted.** Confirmed at `inputs/network.rs:63-73`. Named as a code change: mirror hosts are always dropped with a diag line; declared hosts are dropped when a cache or a resolvable mirror exists, and the download falls over. Two e2e cases added.
- (minor) Exact fallback triggers not named: **accepted.** Section B lists what falls over (4xx/5xx, connection/DNS after retries, dropped host, refused redirect, upstream checksum or length mismatch) and what does not (interrupt, local write error, size cap, URL host outside the grant). `retrying` returns a classified failure.
- (minor) No 1.0 tag to rebuild from: **accepted.** Confirmed by `git tag`. Also found that 1.0 was built after `6df2b7fb` (fetch-parts landed at 13:15). `mirror fetch` takes any worktree; new D12 asks the owner to tag the 1.0 commits; `release publish` will record the commit and tag future releases.
- (minor) Workaround fetches every part, no cleanup, file modes unchecked: **accepted.** Commands now use `--list` and `--categories`, end with `rm -rf`; scenario 4 checks modes, space and cleanup; `chmod -R a+rX` fallback named.
- (minor) `download_exact_scoped` not addressed: **accepted.** It gets no mirror (prebuilt artifacts are not pinned inputs); a comment says so.
- (minor) steam chain may run through Release, not Sources: **accepted.** The table now says "the index InRelease covers that lists the tarball"; the implementer confirms which file first, else steam stays trust on first use in ABOUT.
- (minor) Daily CI time leaves out the xtask build and the submodule checkout: **accepted.** Checkout `submodules: recursive`; wall time stated as 3 to 5 minutes cached, up to 10 cold; daily only.
- (brief) recab ships outside `base.tar.zst`: **checked.** This design changes no recab code. The 1.0 recab drives the update unchanged, and the new Recipe arrives as a base file through `apply-release`. Stated in "Installed 1.0 systems".
- (found in revision) The earlier text said the mirror keeps the update from failing on a dead pin. Wrong: the update runs the booted 1.0 Recipe, which has no mirror. Added the late-update remedy (new release's parts plus `RECIPE_CACHE_DIR`), scenario 4b and D13.
- (owner, 2026-12-07) Conflict 04.1/05.1 settled: the mirror is GitHub release assets in `LevitateOS/mirror`, no R2. Changed: section A layout and hosting, Recipe's default URL and the GitHub asset hosts in its grant (section B), `mirror sync` uploads with `gh`, D1, Dependencies.
- (brief) No unit tests: the Recipe checks are in its existing end-to-end acceptance suite (real binary, loopback server); the rest are VM scenarios and fail-before checks.
