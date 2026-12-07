# Recipe catalog trust

Findings covered: REC-01 (high), REC-02 (high), REC-23 (medium), REC-24 (medium), REC-43 (low).

Code read at tools/recipe 774d93c, tools/gui f525d5d, recipes b90fc71.

## Problem

### REC-01, REC-02: the catalog is trusted on TLS alone

What is true today:

- The official source is `files = "https://raw.githubusercontent.com/LevitateOS/recipes/{rev}/{path}"`, `branch = "master"` (`tools/recipe/src/bin/recipe/runtime.rs:19`). `runtime stage` writes it to `share/recipe/sources/levitate.toml` and copies the recipes checkout beside it (`runtime.rs:669-679`). The OS builder requires both files (`distro/builder/os-recipes/install-tools.rhai:230-232`).
- `fetch()` (`tools/recipe/src/sources.rs:361`) is plain HTTPS with redirects. `fetch_index()` (`:386`) parses the bytes with `catalog::published()` (`tools/recipe/src/catalog.rs:395-449`). That function checks form only: schema, source name, a 40/64-hex commit, file names, and a sha256 and size per file. Nothing checks who wrote the index.
- `refresh()` (`sources.rs:583-609`) keeps whatever parsed, provided the source name matches. `keep()` (`:566-580`) renames it over the old index. No check says the new index is newer than the kept one, so an old index served again is accepted silently. `add_remote()` (`:1049-1075`) keeps the first index the same way.
- `kept()` (`:612-664`) re-reads the kept index from `dirs::cache_dir()/recipe/sources` (`:443`) and checks only its form. That folder is per user. The GUI's "Fetch again" runs `recipe refresh` as the person (`tools/gui/recipe/README.md:280`, `client.cpp:506-512`), so the person's cache and root's cache hold different copies.
- Once an index is trusted, the chain below it is sound. Recipe files are fetched at the index's commit and checked against the index's sha256 and size (`sources.rs:903-935`). Payloads are pinned by sha256 inside the recipes. So **the index is the single trust root for every remote recipe**. Signing it covers the whole chain.
- System scope is root. `default_package_root()` returns `/var/lib/recipe` when euid is 0 (`src/bin/recipe/metadata.rs:42-49`). The GUI runs every computer-wide change through pkexec (`client.cpp:415-421`, policy `org.levitateos.recipe.change`, `auth_admin`). A system package may own files under `etc/` and `usr/` (`system.rs:415-455`, as the audit says).
- The audit's correction holds. When the target root carries a release source, the release refuses catalog copies of its own recipes and of every system group (`sources.rs:132-143`, used at `commands.rs:1676` and `:2127`). Those groups come from the release, which recupdate verifies with Ed25519 (`tools/recupdate/src/release.rs:281-311`). Everything else from a remote source is unsigned: user-scope installs, and system-scope installs of tools and apps. On a root with no release source (standalone hosts), catalog system groups are not refused either.

Two corrections to the audit:

1. The fix "pin the key in the binary, and add it to the index" would break every installed 1.0 system. `catalog::Source` is `#[serde(deny_unknown_fields)]` (`catalog.rs:95-104`) and is parsed from the index's `source` block. A `keys` field in `repo.toml` would be copied into `index.json`, and every 1.0 Recipe would reject the official index. Keys must stay out of `index.json` and `repo.toml`. The top-level `File` struct in `published()` (`catalog.rs:397-402`) does not deny unknown fields, but this design adds nothing to `index.json` at all.
2. `index.json` is deterministic by design: "the same folder at the same commit always gives the same text" (`catalog.rs:175-179`), and CI compares it byte for byte (`commands.rs:777-784`). A serial or expiry inside `index.json` would break that. Freshness data needs its own file.

### REC-23: adding a source gives no trust warning

- The GUI's "Add a source…" is a bare text prompt (`tools/gui/recipe/src/sources.cpp:54-62`). "Add my recipe folder…" opens a folder picker in the home folder (`sources.cpp:72-78`). Both go to `Window::addSource` (`window.cpp:513-529`), then `RecipeClient::addSource` (`client.cpp:514-522`), which calls `change(..., Place::Computer)`. That means pkexec, with `--package-root` set to the computer's store (`client.cpp:53-57`).
- So the GUI's main teaching path, "Use your own recipes, and your own agent" (`sources.cpp:66-80`), makes a folder the person owns into a **system** source. After that, anything running as that person can edit a recipe there, and the next computer-wide install or update runs it as root. polkit asks for the password each time, but the password prompt does not show which code will run.
- The CLI has the same hole. `add_folder()` (`sources.rs:1078-1108`) checks only that the path is a folder. `kind()` (`:408-433`) checks only that the path is absolute. Neither checks ownership, at add time or at use time. When euid is 0, the default local folder is `$XDG_DATA_HOME` or `$HOME/.local/share/recipe/recipes` (`metadata.rs:16-30`). If `HOME` is preserved, that is a folder the person owns.
- A remote source is added after one fetch, with an info line (`commands.rs:2266-2277`). Nothing says that its recipes will run as root when installed for everyone.

Another fact the audit did not note: the person's own installs (`Place::Me`) read the person's store and sources, because no `--package-root` is passed (`client.cpp:59-73`, `:431-434`). The computer's store holds a folder added through the GUI. A "for me" install does not see it, while the Sources page lists it. The current flow is unsafe and also inconsistent.

### REC-24: an older catalog version is offered as an update

- The GUI computes system-software updates itself, at `client.cpp:333-344`. The test is `recipe->version != item.version` (`:340`), so a lower catalog version is offered as "Update".
- Correction: the CLI does the same for the person's store. `updates()` reports `reason: "version"` whenever `to != installed.version` (`tools/recipe/src/bin/recipe/commands.rs:1756-1765`). The GUI reads this through `recipe updates --json` for "me". The CLI also has a correct order function, `updates::is_newer` (`tools/recipe/src/updates.rs:129-185`). Only the upstream check uses it (`commands.rs:1828`).
- A recipe that changes without a version change (`reason: "recipe"`, `:1762`) is a legitimate fix. Today it is also what an older index looks like. Signing with a serial (below) separates the two cases.

### REC-43: recipes CI checks against an unpinned Recipe and checks only the index

- `recipes/.github/workflows/index.yml` clones `https://github.com/LevitateOS/recipe` at the tip with `--depth 1`, builds it and runs `recipe index --check`. That is the whole job. A push to Recipe master changes what the recipes check means, with no record of which version checked.
- Nothing checks that download URLs still resolve. Recipes declare them in `SOURCES` (for example `recipes/ripgrep.rhai:30-35`) and in `.pins` files (`tools/recipe/src/pins.rs`). Index entries carry only host allow-lists (`needs.network`), not URLs.

## Constraints and prior decisions

- Recipe is the package manager. No app store, no Flatpak. Nothing here calls a model or starts an agent.
- No compatibility layers for unreleased formats. But LevitateOS 1.0 and AcornOS 1.0 are installed, and their Recipe reads the live official index. **Whatever is published must stay readable by the 1.0 Recipe** until those systems update. This is a fact about the published data, not a version switch in code: `index.json` keeps its exact format.
- Gates always have an override. Text gives the facts and the way forward.
- CI does quick checks only. The scheduled job proposed here sends HTTP requests and builds nothing.
- The release key is held by the maintainer. The B4/OS-01 topic covers its protection. Release manifests are signed with Ed25519 as raw 32-byte public keys and base64 `.sig` files (`release.rs:153-181`, `xtask/src/tasks/release.rs:115-153`). Using the same format keeps one way of signing in the project.
- `ring` is already in Recipe's lockfile (`tools/recipe/Cargo.lock:1070`), and so is `base64` (`:114`). recupdate verifies with `ring::signature::ED25519` (`release.rs:5`). The static musl build needs no new C dependency.
- The owner commits straight to master with sign-off and works without branches. Branch protection must not require pull requests.

## Options considered

1. **Sign `index.json` itself, `.sig` beside it** (the audit's sketch). This gives authenticity but no rollback protection: every old pair of index and signature stays valid forever. Putting a serial into `index.json` breaks determinism and the byte-equal CI check. Rejected in favour of a separate seal.
2. **Full TUF** (root, targets, snapshot and timestamp roles). It covers everything, but it is heavy for one maintainer and one small repo. The design below borrows TUF's timestamp idea (a signed serial and expiry over a hash) and nothing more. Rejected as too large.
3. **Sign in GitHub Actions with a secret key.** No maintainer step is needed. But REC-02's threat is a compromised GitHub account or repo, and that threat includes the repo's secrets. The only gains would be against CDN or raw-endpoint tampering. Rejected. The maintainer signs locally.
4. **Reuse the release key for catalogs.** One key for the owner to protect. But the catalog changes far more often than releases, the key would have to be used constantly, and standalone Recipe on Fedora or Ubuntu does not carry `/usr/share/levitate/release-keys`. Rejected; this is decision D1.
5. **Rely on signed git commits and branch protection only.** Clients never see git, so they cannot check commit signatures (Recipe speaks HTTPS, not git: `sources.rs:12-13`). Kept as defence in depth only (D5).
6. **REC-23 warning only, no refusal.** A dialog the person clicks through does not stop malware running as that person from editing the folder later. Rejected. Refuse by default and keep an override, as `ssh` StrictModes and sudo's secure path do.
7. **REC-24: the GUI compares versions itself.** That would be a second copy of `is_newer` in C++ that drifts from the first. Rejected. Recipe answers the question for both stores.

## Design

### 1. The seal: a signed statement about one index

A signed source publishes two more files beside `index.json`, in the same repository and at the same branch:

- `index.seal.json`, written by `recipe index --seal`:

  ```json
  {
    "schema_version": 1,
    "source": "levitate",
    "index_sha256": "<64 hex>",
    "index_bytes": 412345,
    "commit": "<the commit index.json names>",
    "serial": 17,
    "signed_at": "2026-12-07T10:00:00Z",
    "expires": "2027-03-07T10:00:00Z",
    "key": "<base64 public key that made the signature, for messages only>"
  }
  ```

- `index.seal.json.sig`: the base64 Ed25519 signature over the exact bytes of `index.seal.json`, then a newline. This is the same format as `release.json.sig`.

`index.json` does not change at all. A 1.0 Recipe never asks for the seal, so it keeps working.

Rules for the keeper's side (`recipe index --seal --key FILE`):

- It first checks that `index.json` on disk is current, as `--check` does. If not, it stops with "run `recipe index` first". The index does not need to be committed yet. `commit()` checks only that the listed recipe files are committed (`catalog.rs:360-372`), never `index.json`.
- The keeper commits `index.json`, `index.seal.json` and `index.seal.json.sig` together, in one commit. The publish flow is: commit the recipe changes; run `recipe index`; run `recipe index --seal --key FILE`; commit the three files in one commit; push. Two separate commits for index and seal would make the window of mismatched files longer for no gain.
- The serial is the committed seal's serial plus one, read from `git show HEAD:index.seal.json`. If no seal is committed, the serial is 1.
- `expires` is `signed_at` plus the source's seal lifetime. The default is 90 days; `--expires-in DAYS` changes it (D3).
- If the index is unchanged and the committed seal is not yet within 30 days of expiry, it says "the seal is current" and writes nothing.
- `commit()` (`catalog.rs:333-377`) adds `:(exclude)index.seal.json` and `:(exclude)index.seal.json.sig` to its `git log` pathspec, beside the existing exclude of `index.json` (`:373-374`). Without this, committing a seal would change "the last commit that changed anything", the index would go stale, and every seal would chase its own tail.
- Order of landing. Until the Recipe pinned in the recipes CI has this exclusion, a committed seal makes `recipe index --check` fail there. So: (1) land the exclusion in Recipe; (2) move the recipes CI pin (`RECIPE_COMMIT`, section 8) to that commit; (3) only then commit the first seal.
- The recipe name `index` becomes reserved. Otherwise `index()`'s owner rule (`catalog.rs:197-209`) would give `index.seal.json` to a recipe named `index`.

Key tools:

- `recipe index keygen --out FILE` writes a 0600 base64 seed and prints the public key line. It matches `cargo xtask release keygen` (`xtask/src/tasks/release.rs:115-137`). The seed never enters a repo.
- The signer could live only in xtask. It lives in Recipe instead, because a third-party keeper needs it too.

### 2. Keys live with the source definition, not in the index

The source file `NAME.toml` gains two fields (`Declared`, `sources.rs:174-184`):

```toml
files = "https://raw.githubusercontent.com/LevitateOS/recipes/{rev}/{path}"
branch = "master"
keys = ["<base64 primary>", "<base64 offline backup>"]
```

or, for a deliberately unsigned source:

```toml
files = "https://example.org/r/{rev}/{path}"
branch = "main"
unsigned = true
```

- A remote source must have exactly one of `keys` (one or more) or `unsigned = true`. `kind()` reports a source with neither as a Problem for that one file. The text is: "levitate-extra names no key. Next: `recipe source remove levitate-extra`, then add it again with `--key KEY` (from its keeper), or with `--unsigned` to trust it on HTTPS alone." Other sources keep working (`all()` collects problems per file, `:480-524`).
- `OFFICIAL_SOURCE` (`runtime.rs:19`) gains the project's two catalog public keys. Every image and standalone stage writes them into the root-owned `/usr/share/recipe/sources/levitate.toml`. That is "pinned in the binary" in effect: the binary carries the constant, and the file under `/usr` comes from it and belongs to the same release. A person's own store may define its own `levitate.toml`, as today (`sources.rs:11-12`). That affects only their own installs. On the computer's store, doing so needs root.
- Folder sources (`path`) take no keys. Their trust is the folder's ownership (section 5).

### 3. What the client does: verify, then keep

`refresh()`, `add_remote()` and the first-use fetch in `index()` change from "fetch index, parse, keep" to:

1. Fetch `index.seal.json` and `.sig` (limit 64 KiB each). A missing seal on a source with `keys` is a refusal: "levitate publishes no seal at https://…/index.seal.json, so its index cannot be checked; the index from 2026-12-01 stays in use."
2. Verify the signature against the source's `keys`, using the same code shape as recupdate's `verify()` (`release.rs:281-294`).
3. Check `source` against the source's name, and `expires` against the clock.
4. Check the serial against the floor (below). A higher serial is accepted. An equal serial is accepted only with the same `index_sha256` (nothing new). A lower serial is refused.
5. Fetch `index.json` at the same branch. Check its sha256 and size against the seal, and its `commit` against the seal's. Then parse it with `published()` as today.
6. Keep all three files together as one set and raise the floor (below).

**Keeping is atomic.** `keep()` today renames one file (`sources.rs:566-580`). Three files with three renames could leave a set that does not match after a crash or a full disk, and every later read would then fail. So `keep()` writes the three files into a new folder `set-<serial>-<random>` inside the kept folder, then points the symlink `current` at it with one `rename()` of a new symlink over the old one. Readers follow `current`. The previous set is deleted only after the swap. A crash leaves either the old set or the new set in use, never a mix. A leftover `set-*` folder that `current` does not name is deleted on the next keep.

**A mismatch right after a publish is not an attack.** The client fetches the seal and the index from `raw.githubusercontent.com` at the branch name (`sources.rs:386-400`). That endpoint caches each file on its own for a few minutes. Even with one commit, a client can get a new seal with an old index, or the reverse, for a short time after each push. So the two kinds of refusal get different words:

- index sha256, size or commit does not match the seal: "levitate's index and its seal do not match yet. This happens for a few minutes after the keeper publishes. The index from 2026-12-01 (serial 17) stays in use. Next: try again in a few minutes." No `problem` file is written for this case unless it still fails on a fetch more than one hour after the seal's `signed_at`. Then the text adds "If it stays, tell the keeper."
- bad signature, unknown key, wrong source name, or an older serial: the stronger wording below, which says someone may be serving a bad copy.

The GUI shows the first case as a notice, not an error.

Each refusal records its text in the kept folder's `problem` file, as failures do today (`sources.rs:600-606`). The last good index stays in use, as now. Messages follow the house style, for example:

> levitate's index at https://raw.githubusercontent.com/… is serial 12, older than serial 17 that this computer already checked. Someone may be serving an old copy. The index from 2026-12-01 (serial 17) stays in use.
> Next: try again later. If it stays, tell the keeper (LevitateOS). To accept the older index anyway: recipe refresh levitate --accept-older

**Every read is verified again.** `kept()` (`:612-664`) and `shipped_copy()` (`:538-551`) check the kept or shipped seal's signature and the index's sha256 on each read. They do not check expiry on reads (see Freshness). Ed25519 verification of a 64 KiB file is microseconds. This closes the hole where a root run reads a cache the person can write: whichever cache is read, it is only as good as its signature.

**What an image ships.** `runtime stage` copies the recipes checkout into `share/recipe/sources/levitate` (`runtime.rs:669-679`). Two cases:

- By default, `stage` requires a seal in the checkout that verifies against `OFFICIAL_SOURCE`'s keys and matches the checkout's `index.json`. Otherwise it stops: "the recipes checkout has no seal that matches its index. Seal it (recipe index --seal), or stage a development image with --unsealed."
- `stage --unsealed` is the override, for local development images. It ships `index.json` with no seal. Such a shipped copy raises no floor. `shipped_copy()` uses it only until the first verified refresh, and `source list` marks it "shipped copy, not sealed (development image)". A dev build therefore needs neither the catalog key nor a new serial.

A seal made locally but never pushed must not ship in a release. Its serial would become a floor that the public catalog never reached, or reached with a different index, and installed systems would refuse the real catalog until the keeper passed it. So the release tools check it. `cargo xtask release publish` (`xtask/src/tasks/release.rs:165`) and the standalone release (`xtask/src/tasks/recipe_release.rs`) read the shipped `index.seal.json` from the release tree and refuse unless the same bytes are in the history of `LevitateOS/recipes` master (`git log origin/master -- index.seal.json` finds that blob after a fetch). Text: "the shipped catalog seal (serial 18) is not on LevitateOS/recipes master. Push it first, or build with stage --unsealed." Override: `--allow-unpublished-seal`, which prints the floor risk in one line.

**The rollback floor.** The highest verified serial per source is the maximum of:

- the kept copy in the reading user's cache;
- the shipped copy's seal in `/usr/share/recipe/sources/NAME/` (an image never accepts anything older than what it shipped);
- `<package_root>/trust/NAME.json` (`{"serial": 17, "index_sha256": "…", "at": "…", "accepted_older": null}`). Only that store's owner writes this file, whenever its owner verifies a newer seal. For the computer's store, root writes `/var/lib/recipe/trust/`. A person's GUI refresh cannot lower it, and wiping `/root/.cache` does not reset it.

Readers take the maximum. Only the owner raises the store's file. `remove` of a source deletes its trust file, so removing and re-adding a source is the deliberate way to reset the floor.

**A refresh by someone who does not own the store.** The GUI's "Fetch again" runs `recipe refresh --package-root /var/lib/recipe` as the person, with no pkexec (`client.cpp:506-512`). That run reads the store's trust file for the floor, verifies the seal, and keeps the new set in the person's own cache, which raises that cache's floor. It cannot write `/var/lib/recipe/trust/`, so it skips that write without a word and reports success. The computer's floor rises the next time root refreshes, which every system install does first (`sources.rs:743-758`).

**Accepting an older index on purpose.** `refresh NAME --accept-older` keeps the older set and writes `accepted_older: {"serial": 12, "index_sha256": "…"}` into the store's trust file. The floor check passes a seal that matches that record exactly, even though the shipped copy or another cache holds a higher serial. The record is cleared as soon as a seal with a serial above the floor is verified. Without write access to the store (the person against the computer's store), the override holds for that one refresh only, and Recipe says so: "accepted for this refresh only; run it as root to keep accepting serial 12." The text names the real serial.

**Freshness.** `expires` is checked only on seals fetched now. An expired fetched seal is refused ("the keeper has not re-signed since 2026-09-07"), and the kept index stays in use. Kept and shipped copies are used offline regardless of age, with the "fetched N days ago" notice `source list` already prints (`commands.rs:2227-2236`). This keeps the shipped catalog usable on a machine with no network (the property in `sources.rs:15-18`). An attacker who blocks the network can only stop updates. They cannot inject an old index, because the floor already holds the newest serial seen. Override: `recipe refresh NAME --accept-expired`.

**Install-time fetch.** `fetch(..., Purpose::Install)` already refreshes first and falls back to the kept index with a warning (`sources.rs:743-758`). It inherits all of the above unchanged.

**Overrides, all explicit and all printed:**

| Gate | Override | Effect |
|---|---|---|
| Bad or missing signature on a signed source | Re-add it with `--unsigned` | Recorded in the toml. Each install from it prints "unsigned source". |
| Older serial | `refresh NAME --accept-older` | Kept. The store's trust file records the accepted serial and sha256 until a newer seal arrives. Prints what was replaced. |
| Index and seal do not match | none needed | Transient; the kept index stays in use. Nothing older is offered, so no override applies. |
| Expired seal | `refresh NAME --accept-expired` | Kept for this refresh only. |
| Unsigned source in system scope | `--unsigned` given at add time | Warning on each system install from it. |

`source list` (text and `--json`) shows, per remote source, `signed: true|false`, `serial`, `sealed_at`, `expires`, and the key fingerprint (first 16 hex of the key's sha256). The GUI shows the same on the Sources page.

### 4. Third-party sources

`recipe source add ADDRESS [--key KEY]... [--unsigned]`:

- `--key KEY` (repeatable): verify as above, then write `keys`.
- `--unsigned`: today's behaviour, written down as `unsigned = true`.
- Neither flag: fetch the seal. If one exists, stop and show its fingerprint:

  > acme publishes a signed index (key 3f9a…c21e). Check that key with its keeper, then run:
  > recipe source add https://github.com/acme/recipes --key <base64 key>
  > or add it without checking signatures: … --unsigned

  If no seal exists, stop and offer only `--unsigned`.

  This is trust on first use with a person in the loop. Recipe never pins a key silently (D4).
- `--check` (new): fetch, verify what can be verified, and print or `--json` what the source says about itself (title, keeper, address, recipe count, signed or not, fingerprint, serial). It writes nothing. The GUI uses it (section 6).

### 5. Folder sources in system scope (REC-23)

When the store being changed is the computer's (euid 0), a folder source is safe only if the folder and every ancestor up to `/` are owned by root and not writable by group or others (sticky `/tmp`-like parents do not count as safe). This is the same rule sudo applies to `secure_path` and ssh applies with StrictModes. The check is made:

- at `source add --path` (`add_folder`, `sources.rs:1078`);
- each time a folder source is read for a system change: `listing()`, `find()` and resolving `SOURCE:NAME`. The add-time check alone does not help once the folder's mode or owner changes;
- for the default local folder (`metadata.rs:16-30`) when euid is 0, so that a preserved `HOME` cannot slip a person's folder in.

Refusal text:

> /home/vince/recipes is owned by vince: anything running as vince could change a recipe there, and the next install for everyone would run it as root.
> Next: install it for yourself only (recipe source add --path /home/vince/recipes, without sudo), or copy it to a root-owned folder and add that:
> sudo install -d -o root -g root -m 0755 /var/lib/recipe/folders/recipes
> sudo cp -r /home/vince/recipes/. /var/lib/recipe/folders/recipes/
> sudo recipe source add --path /var/lib/recipe/folders/recipes
> To add it anyway: --allow-unsafe-folder

The suggested place is under `/var`, not `/usr/local`. On an A/B install each root, `/usr` included, is mounted read-only, and only `/var` is shared and writable (`tools/recab/REQUIREMENTS.md:15`, `:78`). A folder under one root's `/usr` would also be missing from the other root. `/var/lib/recipe/folders/NAME` passes the ownership rule: `/`, `/var`, `/var/lib` and `/var/lib/recipe` are root-owned and not writable by others on both OSes. Recipe prints the commands with the real folder name filled in. `cp` without `-p` makes root the owner of the copies.

`--allow-unsafe-folder` writes `unsafe = true` into the folder's toml. Later system reads then warn instead of refusing. The person's own store has no such check: their folder, their rights.

Remote sources added in system scope print one plain line after adding: "Recipes from acme run as root when installed for everyone. Signed by key 3f9a…c21e." (or "Unsigned: trusted on HTTPS alone.").

### 6. GUI: add a source

Changes in `tools/gui/recipe`:

- "Add a source…" opens a small page instead of `QInputDialog` (`sources.cpp:54-62`). It has an address or folder field, and **For: Only me / Everyone on this computer**. The default is Only me. "Add my recipe folder…" (`sources.cpp:72-78`) always means Only me. That fixes the inconsistency where "me" installs did not see the folder.
- Before anything is written, the GUI runs `recipe source add --check … --json` as the person (no pkexec) and shows what the source says: title, keeper, address, the number of recipes, and "Signed by key 3f9a…c21e" or "Not signed". For "Everyone on this computer" it adds one sentence: "Recipes from this source run with full rights over this computer when installed for everyone." The person then presses Add.
- Only me runs `recipe source add …` without pkexec, against the person's store. Everyone runs it through `change(…, Place::Computer)` as today.
- When Recipe refuses (no key, unsafe folder), the page shows Recipe's own text and an "Add anyway" button. The button reruns the command with the override Recipe named (`--unsigned` or `--allow-unsafe-folder`). The GUI does not invent its own words for the gate.
- The Sources page lists both stores ("For everyone" and "Only for me"), with the signed or unsigned state and when each was fetched.
- A signed-key field is offered only when `--check` says the source is signed and no key was given. It is prefilled with nothing: the person pastes the key from the keeper.

### 7. Updates are offered only when newer (REC-24)

- `updates()` (`commands.rs:1731-1788`) uses `updates::is_newer(to, &installed.version)`:
  - newer version: `reason: "version"` (an update);
  - same version, different recipe file: `reason: "recipe"` (an update; with signed sources this can only come from a higher serial, never from a replay);
  - older version: not an update. It goes into a new `older` array: `{"name", "source", "installed", "catalog", "note": "the catalog has an older version than the one installed"}`.
- **New: `recipe --system updates --json`** is a reporting command on the system route, beside `Installed` and `State` (`system_route.rs:965-966`, `:1028-1029`). It reads the system receipts (`system.rs:35-50`: name, version, recipe digest) and gives the same shape as the person's `updates`. The release-carried rule stays the same (`commands.rs:1738-1741`) as a filter.
- **Which root it reports on.** On an A/B system, `--system updates` compares the catalog against the **other** root's receipts, because that is where `--system install` and `--system update` land. A package the other root already holds at the catalog's version is not offered. This carries over the GUI's `taken` rule (`client.cpp:336-340`), so an update that is already staged is not offered again. The JSON names the root it read (`"root": "B"`). On a single-root system it reads the running root.
- The GUI deletes its own loop at `client.cpp:333-344` and reads `--system updates --json`, as it already does for the person's store. An `older` row shows on the item as "The catalog now has 1.2, older than the 1.3 installed here", with no Update button.
- **The update action refuses to go backwards, too.** Today `recipe update NAME` resolves the catalog recipe and runs it with no version check. The only short-cut is "same recipe file" (`commands.rs:339-380`). The system route's update has no check either (`system_route.rs:1109-1123`, `:1366-1378`). So both change: when `updates::is_newer(installed, catalog)` is true, `update` refuses before it runs anything:

  > ripgrep: the catalog has 15.1.0, older than the 15.2.0 installed. Nothing was changed.
  > Next: wait for the catalog to catch up. To install the older version anyway: recipe update ripgrep --allow-older (or recipe install levitate:ripgrep)

  `--allow-older` exists on both routes (`recipe update` and `recipe --system update`). On the system route the receipt compared is the target root's (the other root on A/B).
- Installing the older version on purpose stays possible with `install SOURCE:NAME` as well. Recipe then prints one line: "installs 1.2 over 1.3 (older)".

### 8. Recipes repo CI and scheduled checks (REC-43)

- `index.yml` pins Recipe to a full commit SHA. It uses `git fetch --depth 1 origin <sha>` and checks out that SHA, and the SHA lives in one line of the workflow (`RECIPE_COMMIT: …`). The pin moves when the superproject's `tools/recipe` pin moves; the person bumping the submodule bumps both in the same session.
- The push job runs `recipe index --check` and then `recipe index --check-seal`. The second checks that `index.seal.json` names the current index's sha256 and commit, that the signature verifies against the public keys in `.github/catalog-keys` (a copy for CI only; clients never read it), and that the seal has not expired. A push that changes recipes without re-sealing fails with "Next: `recipe index --seal --key FILE` and commit the seal."
- A new scheduled workflow, `downloads.yml`, runs daily at a fixed hour, plus `workflow_dispatch`. Its steps:
  1. `recipe check-downloads .` (new command, sketched after this list). It reads every recipe's `SOURCES` constant and every `.pins` row through `pins.rs`, sends one HEAD (or a 1-byte ranged GET where HEAD is refused) per URL with a 20 s timeout, and lists those that do not answer 200 or 206. For `.pins` rows it also compares the size, since a `Pin` carries `bytes` (`pins.rs:59-62`). `SOURCES` entries declare only `url` and `sha256` (`recipes/ripgrep.rhai:30-35`), so for them only the status is checked. It runs nothing from the recipes and fetches no bodies.
  2. `recipe index --check-seal --warn-days 21`. This fails when the seal expires within 21 days. GitHub mails the owner on a failed scheduled run, so the maintainer gets the reminder to re-seal without a separate tool.

  It needs no build beyond the pinned Recipe binary, which the job caches by SHA. It takes a few minutes, so it stays inside "quick checks only".
- The project-mirror topic (REC-07, ACO-05) decides which URL is primary. `check-downloads` checks every URL a pin lists, so the mirror adds rows without needing changes here.

`check-downloads` takes one folder. Its text output is one line per dead URL ("firefox.pins: https://dl-cdn… 404"). `--json` gives the same rows. Exit 1 if any URL is dead.

### 9. GitHub side (REC-02 defence in depth)

- Protect `master` of LevitateOS/recipes: no force push, no deletion. Do not require pull requests (the owner pushes directly). Require 2FA on the organisation.
- Do not require GPG-signed commits. The seal already proves the maintainer released the index, and commit signatures are not visible to clients (D5).
- Once the seal is live, the remaining push-access risk is "a commit lands but is never sealed". Clients ignore such a commit, and CI fails visibly.

### 10. Keys and the compromise runbook

- Two catalog keys, generated offline: a primary key on the maintainer machine, encrypted at rest, and a backup kept offline. The procedure follows the B4/OS-01 topic. Both public keys go into `OFFICIAL_SOURCE`.
- Rotation and compromise: publish a release (OS and standalone) whose `OFFICIAL_SOURCE` drops the bad key, and seal with the other key from then on. Until a machine updates, it still accepts the bad key. The runbook says so plainly, and the note on that release says "update now". A remote revocation list was considered and rejected for now (D1 note): the only party who could sign it is the same maintainer whose key may be lost.
- `docs/release-engineering.md` gets a short "catalog seal" section next to the release key section: commands, the 90-day re-seal habit, and the CI reminder. This doc is edited when the design is built, not in this round.

## Changes by component

| Where | What changes |
|---|---|
| `tools/recipe/src/catalog.rs` | `SEAL_FILE`, `SEAL_SIG_FILE` constants. A `Seal` type that parses and checks `index.seal.json`. `commit()` excludes the two seal files (`:373-374`). Reserve the recipe name `index`. Signing helper (ring Ed25519 from seed). |
| `tools/recipe/src/sources.rs` | `Declared` gains `keys`, `unsigned` (remote) and `unsafe` (folder). `Kind::Remote` carries `Trust::Keys(Vec<…>) / Trust::Unsigned`. `fetch_index()` becomes seal-first. `keep()` writes the three files into a new set folder and swaps the `current` symlink in one rename, then writes the store's `trust/NAME.json` when it can (skipped quietly without write access). The trust file holds `accepted_older`. A mismatch between index and seal is reported as transient. `kept()` and `shipped_copy()` verify on read. `refresh()` takes the `accept_older` and `accept_expired` options. `add_remote()` takes keys or unsigned and refuses with the fingerprint text. `add_folder()` and folder reads check ownership when euid is 0. `listing()` adds signed, serial, expires and fingerprint. `remove()` deletes the trust file. |
| `tools/recipe/src/bin/recipe/cli.rs` | `source add --key`, `--unsigned`, `--check`, `--allow-unsafe-folder`. `refresh --accept-older`, `--accept-expired`. `index --seal --key FILE [--expires-in DAYS]`, `index --check-seal [--warn-days N]`, `index keygen --out FILE`. New `check-downloads FOLDER`. |
| `tools/recipe/src/bin/recipe/commands.rs` | `source_command` (`:2193-2290`) prints the trust lines. `updates()` (`:1756-1765`) uses `is_newer` and adds `older`. `Commands::Update` (`:339-380`) refuses an older catalog version unless `--allow-older`. Index command (`:768-790`) gains seal and check-seal; `--seal` accepts an uncommitted but current `index.json`. `check-downloads` implementation (reads `SOURCES` through `needs::declaration`, `.pins` through `pins.rs`; size checked for `.pins` rows only). |
| `tools/recipe/src/bin/recipe/system_route.rs` | New reporting command `Updates` beside `Installed` and `State`, reading the other root's receipts on A/B and leaving out what that root already holds. The update action (`:1109-1123`, `:1366-1378`) refuses an older catalog version unless `--allow-older`. |
| `tools/recipe/src/bin/recipe/runtime.rs` | `OFFICIAL_SOURCE` (`:19`) gains `keys = [...]`. `stage` requires a verifying seal that matches the index; `--unsealed` ships the index without a seal for development images. |
| `xtask/src/tasks/release.rs`, `recipe_release.rs` | Publish refuses a shipped seal that is not in `LevitateOS/recipes` master's history; override `--allow-unpublished-seal`. |
| `tools/recipe/src/bin/recipe/metadata.rs` | When euid is 0, the default local folder gets the same ownership check, or is skipped with a notice. |
| `tools/recipe/docs/` and `REQUIREMENTS.md` | Seal format, trust rules and overrides. |
| `distro/builder/os-recipes/install-tools.rhai` (`:230-232`) | Also require `usr/share/recipe/sources/levitate/index.seal.json` and `.sig`, unless the tree was staged with `--unsealed` (then the builder prints that the image is a development image). |
| `recipes/` | Commit `index.seal.json` and `.sig` in the same commit as `index.json`, after the CI pin has moved (section 1). `.github/catalog-keys` (public keys, for CI). `index.yml` pinned, plus `--check-seal`. New `downloads.yml`. README section "Sealing the index". |
| `tools/gui/recipe/src/sources.cpp`, `window.cpp`, `client.cpp` | Add-source page with scope choice, `--check` preview and "Add anyway". Sources page lists both stores with trust state. `client.cpp:333-344` loop removed. Reads `--system updates --json`. `older` rows shown without Update. `addSource` takes the scope (`:514-522`). |
| `tools/gui/recipe/src/shots.cpp` | Stories: signed remote add, unsigned refusal then "Add anyway", unsafe folder for everyone, folder for me, older catalog version shown without Update. |
| `tools/recipe/src/updates.rs` | No change. `is_newer` becomes the one comparator. |

No change to `index.json`'s format, to `catalog::Source`, or to `repo.toml`.

## Installed 1.0 systems

- **The published data stays readable by 1.0.** `index.json` keeps its exact format and the seal files are extra. A 1.0 Recipe keeps listing and installing from the official source as before, unverified. Nothing breaks on the day the seal is first published.
- **Verification arrives with the next release.** On LevitateOS, `/usr/bin/recipe` and `/usr/share/recipe/sources/levitate.toml` are base files of the image. The next release (1.1) carries both, applied by `recupdate` and `recipe apply-release` (on A/B, into the other root; on mutable installs, in place). From the first boot of 1.1, every official index is verified and the floor starts at the shipped seal's serial. This depends on the release update path topic, where the 1.0→1.1 path is not yet proven (OS-13, ACO-07).
- **What carries each part, and recab.** This design changes no recab code. Recipe (`levitate-recipe`) and recupdate are rootfs tools, so they are in the base tree and in `base.tar.zst` (`distro/builder/src/pipeline/live_tools.rs:34-51`, `ToolLayer::Rootfs`). recab is an overlay tool, copied from the live medium at install time and not in `base.tar.zst`, so an update keeps the 1.0 recab in the new root. That does not matter here: the 1.0 recab only places the new base into the other root; the trust checks live in the new `/usr/bin/recipe`. The Recipe GUI reaches a system through the `rec-apps` group recipe (`distro/builder/src/desktop_apps.rs:20-22`), which comes with the release's group recipes. So the new GUI and the new CLI flags it calls (`source add --check`, `--system updates`) arrive in the same release.
- **AcornOS 1.0:** the same, through its update path once one exists and is proven (OS-13). Until then, the documented way to get catalog verification on AcornOS is a reinstall from the 1.1 ISO. The release note says so.
- **Standalone Recipe (0.2.0 on Fedora or Ubuntu):** there is no update channel (REC-17), so users get verification by running the one-line installer again with the next Recipe release. The release note and the Recipe page say so.
- **Sources added on 1.0:** a third-party remote source a person added on 1.0 has no `keys` and no `unsigned`. After the update it shows as a Problem with the way forward (section 2). Recipe does not trust it silently, and it does not migrate the file either.
- **Folder sources added as system sources through the 1.0 GUI:** after the update, system reads of such a folder are refused, with the text in section 5. This is intended: it is the exact hole REC-23 describes.
- **A/B fallback:** if `/var/lib/recipe` is shared between roots and the person boots back into a 1.0 root, the 1.0 Recipe reports a source toml with `keys` as one unreadable file (`Declared` is `deny_unknown_fields`). The shipped `levitate.toml` lives in each root's own `/usr`, so the official source is unaffected. Accepted, and noted in the release note.
- **Mitigation until 1.1:** turn on GitHub branch protection and org 2FA now (section 9). Both are free and protect 1.0 users too. Start sealing as soon as the Recipe side exists, so the serial history begins before 1.1 ships.

## Verification

New Recipe e2e test file `tools/recipe/tests/e2e/catalog_trust.rs`. It serves a source from a loopback HTTP server, which `check_address` allows (`sources.rs:303-323`), and generates a throwaway key in the test. Cases:

- `signed_refresh_keeps_index`: valid seal, serial 1, then 2: kept, floor 2.
- `older_serial_refused_kept_stays`: serve serial 1 after 2: refused, kept index unchanged, `problem` text as designed; `--accept-older` accepts.
- `equal_serial_other_index_refused`.
- `bad_signature_refused` and `unknown_key_refused`.
- `index_hash_mismatch_refused`: seal fine, index altered.
- `expired_fetched_seal_refused_offline_kept_used`: an expired fetch is refused; the kept copy is still used when the server is down.
- `tampered_cache_detected`: edit the kept `index.json`; the next `list` reports it, and an install refuses.
- `floor_survives_cache_wipe`: delete the cache; the store's `trust/` file still refuses the old serial.
- `source_without_key_is_problem` and the `add` fingerprint refusal text; `--unsigned` adds and warns on install.
- `system_folder_owned_by_user_refused` (runs as root in the root e2e set) and `--allow-unsafe-folder`.
- `updates_never_offers_older`: the person's store and `--system updates --json` both put a lower catalog version in `older`, not `updates`.
- `update_refuses_older`: `recipe update NAME` with a lower catalog version refuses and changes nothing (fail-before: on today's code it installs the older version); `--allow-older` installs it.
- `seal_excluded_from_commit`: committing a seal leaves `index --check` passing.
- `seal_on_uncommitted_index`: `index --seal` succeeds on a current but uncommitted `index.json`, and one commit of the three files leaves `--check` and `--check-seal` passing.
- `index_seal_mismatch_is_transient`: serve a new seal with the old index; the refusal uses the transient text, writes no `problem` file, and the kept index stays.
- `refresh_without_store_write`: refresh as a user against a store they cannot write; it succeeds, keeps the set in the user's cache, and leaves the store's trust file as it was.
- `accept_older_survives_higher_shipped_copy`: with a shipped seal at serial 3, `--accept-older` of serial 2 holds across a second refresh, and is cleared by serial 4.
- `keep_is_atomic`: leave a half-written `set-*` folder (index only, no seal) beside a good set, as a crash before the swap would; reads still use the good set through `current`, and the next keep deletes the stray folder.
- `stage_unsealed`: `runtime stage` refuses an unsealed checkout; `--unsealed` ships it, and the shipped copy raises no floor.

These are Recipe's existing CLI end-to-end tests (`tools/recipe/tests/e2e/`): each runs the `recipe` binary against a loopback server and real files. They are not unit tests.

GUI stories in `shots.cpp`, listed in the components table. They run offscreen against the stand-in. Their argument expectations follow the existing `kinds(...)` checks (`shots.cpp:464`).

VM scenario (local, libvirt session domain): **`catalog-trust`** in `testing/install-tests/src/scenarios/`. It runs after `install` on the 1.1 candidate ISO:

1. `recipe source list --json` shows `levitate` with `signed: true` and the expected fingerprint, and the shipped serial.
2. `recipe refresh levitate` succeeds against GitHub, and the serial is at least the shipped one.
3. Corrupt `/root/.cache/recipe/sources/levitate-*/current/index.json`; `recipe --system install levitate:ripgrep` refuses with the tamper text, then succeeds after `recipe refresh`.
4. `mkdir /home/user/r && recipe source add --path /home/user/r` as root is refused with the ownership text. Then the three commands the text prints are run as given, and the add of `/var/lib/recipe/folders/r` succeeds.
5. On the A/B install, `recipe --system updates --json` names the other root, and a package already staged there at the catalog version is not listed.

Run this on both LevitateOS and AcornOS.

CI: the recipes push job proves sealing per push. `downloads.yml`'s first scheduled run proves the liveness check.

The design counts as done when all e2e cases and stories pass and the `catalog-trust` scenario passes on both OSes.

## Owner decisions

- **D1 Catalog key: separate or reuse the release key?** Recommended: a separate pair of catalog keys (primary plus offline backup), both pinned. Keep the release key for releases only. No remote revocation list for now; rotation goes through a release.
- **D2 Who signs: the maintainer locally, or CI with a secret?** Recommended: the maintainer, locally, with `recipe index --seal`. Signing in CI does not stop REC-02's threat.
- **D3 Seal lifetime.** Recommended: 90 days, with the CI warning 21 days before expiry. Shorter lifetimes mean more re-sealing by hand; longer ones let a frozen catalog look current for longer. The trade-off to weigh: anyone who can serve the branch (a taken-over GitHub account, or an attacker at the CDN) can keep clients on the newest valid seal they hold, and so hold back security fixes, for up to the lifetime. With 90 days that freeze window is up to 90 days; with 30 days it is 30, at three times the re-sealing.
- **D4 Third-party sources: how is a key trusted?** Recommended: `--key` or an explicit `--unsigned`, never silent pinning. When no flag is given, Recipe shows the seal's fingerprint and the exact command.
- **D5 GitHub protections.** Recommended: protect `master` against force push and deletion, and require org 2FA. No required pull requests, no required GPG-signed commits.
- **D6 Folder sources in system scope.** Recommended: refuse folders not owned by root (or writable by others) at add time and at each system read, with `--allow-unsafe-folder` as the override.
- **D7 Older catalog versions.** Recommended: never an update, neither offered nor run by `update`. Shown as a note. `update --allow-older` or `install SOURCE:NAME` can still downgrade on purpose, and say so.
- **D8 GUI default scope for "Add a source".** Recommended: Only me. "Add my recipe folder" is always Only me.
- **D9 When to start sealing.** Recommended: as soon as the Recipe side lands and the recipes CI pin has moved to it (section 1, order of landing), before 1.1 is built, so 1.1 ships a sealed catalog copy and a real serial floor.
- **D10 Shipped seals must be public.** Recommended: release publish (OS and standalone) refuses a shipped seal that is not in `LevitateOS/recipes` master's history, with `--allow-unpublished-seal` as the override. Development images use `stage --unsealed` and ship no seal and no floor.
- **D11 Root-owned place for shared recipe folders.** Recommended: `/var/lib/recipe/folders/NAME`, suggested by Recipe's refusal text. `/usr/local` is read-only on A/B and not shared between roots.

## Dependencies and size

Needs:

- **The signing key protection topic (B4: OS-01, LEV-04):** how the two catalog keys are generated, backed up and encrypted.
- **The release update path topic (1.0→1.1, OS-13, ACO-07, RAB-09, OS-26):** to reach installed systems.
- **The standalone Recipe topic (REC-03, REC-17, REC-18):** to reach standalone installs, and to sign what carries `OFFICIAL_SOURCE` there.

Coordinates with:

- **The project binary mirror topic (REC-07, ACO-05, REC-35):** `check-downloads` checks the mirror's rows too, and a signed index makes a mirror of recipe files safe to add later.
- **The trust-on-first-use pins topic (REC-22).**
- **The GUI pkexec stop topic (REC-09):** both change the computer-wide flows of the same app.

Unblocks: REC-08 (security refresh). A scheduled, trustworthy catalog update path needs this first.

Size:

| Part | Size |
|---|---|
| Recipe seal, verify, floor, overrides, source add/check, folder ownership | M |
| `updates` order and `--system updates` | S |
| `check-downloads` and the recipes CI | S |
| GUI add-source page, both stores, stories | M |
| `catalog-trust` VM scenario | S |
| **Overall** | **L** |

## Review response

One reviewer, verdict "accept with changes", ten points.

- (major) `recipe update` still downgrades; only the offer was fixed. **Accepted.** Confirmed at `commands.rs:339-380` and `system_route.rs:1109-1123`, `:1366-1378`. Section 7: `update` on both routes refuses an older catalog version, with `--allow-older` as the override. New e2e case `update_refuses_older` (fail-before on today's code). D7 updated.
- (major) The REC-23 refusal points to `/usr/local`, read-only on A/B. **Accepted.** Confirmed at `tools/recab/REQUIREMENTS.md:15`, `:78`. Section 5 now suggests `/var/lib/recipe/folders/NAME` and prints the exact `install -d`, `cp` and `source add` commands. The VM scenario runs them. New D11.
- (major) Two-commit publish plus raw.githubusercontent caching gives false tamper refusals. **Accepted.** Confirmed: `commit()` checks only the listed recipe files (`catalog.rs:360-372`). Section 1: `--seal` runs on a current, uncommitted index, and the index and both seal files go in one commit. Section 3: an index-seal mismatch is worded as transient, writes no `problem` file within the first hour, and the GUI shows it as a notice. Bad signature and older serial keep the strong wording. New e2e cases.
- (major) `runtime stage` gate has no override, and unpushed seals can ship as floors. **Accepted.** Section 3 "What an image ships": `stage --unsealed` for development images (no seal, no floor); release publish refuses a shipped seal not on recipes master, override `--allow-unpublished-seal`. Components table and the builder row changed. New D10.
- (minor) GUI refresh as the person cannot write the store's trust file. **Accepted.** Section 3: such a refresh reads the store's floor, keeps the set in the person's cache, skips the trust write quietly and reports success. New e2e case `refresh_without_store_write`.
- (minor) `--accept-older` is undone by the maximum rule. **Accepted.** The store's trust file gains `accepted_older` (serial and sha256), which the floor check honours until a newer seal arrives. Without write access it holds for one refresh, and Recipe says so. Overrides table and an e2e case changed.
- (minor) `keep()` of three files is not atomic. **Accepted.** Section 3: files go into a new set folder, and a `current` symlink is swapped with one rename. E2e case `keep_is_atomic`.
- (minor) `--system updates` does not say which root, and drops the GUI's `taken` rule. **Accepted.** Confirmed at `client.cpp:336-340`. Section 7: on A/B it compares against the other root and leaves out what that root already holds; the JSON names the root. VM scenario step 5.
- (minor) CI pin order trap, and `SOURCES` URLs have no size. **Accepted.** Confirmed at `catalog.rs:373-374`, `recipes/ripgrep.rhai:30-35`, `pins.rs:59-62`. Section 1 states the order of landing; section 8 checks size for `.pins` rows only and status for `SOURCES` URLs. D9 updated.
- (minor) The freeze window is not named. **Accepted.** D3 now names it.

Uncovered findings: none were listed. Both standing facts were checked. recab: this design changes no recab code, and Recipe and recupdate are rootfs tools in `base.tar.zst` (`live_tools.rs:34-51`), so the update carries them; noted under "Installed 1.0 systems". Unit tests: none planned; the e2e cases are the existing CLI end-to-end tests that run the binary, and the rest is GUI stories and a VM scenario.
