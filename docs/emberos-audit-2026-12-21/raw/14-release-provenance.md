# EmberOS 1.2 serial 3 — release engineering / provenance audit (auditor 14)

Scope: release build reproducibility, `release.json`/`stable.json` fields, SOURCES.txt /
licence files / source-mirror completeness and checks, mirror gate, tags and source/submodule
pins, gate-report integrity, publish checks, asset sizes/hashes, website data consistency,
GitHub settings (PVR, security.txt, descriptions), tag signing, tested-runs accuracy in the
release body, `--allow-missing-hardware` handling, plain-key warning.
Local release folder `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI`, gate reports
`20261221T092554Z-c0f734b9508b` (release level) and `20261221T123018Z-6a57d389524d` (published
level), `xtask/src/tasks/release/*`, `xtask/src/tasks/gate.rs`, `docs/release-*.md`,
`docs/website/src/releases/emberos-1.2.json`, live GitHub objects (GET only).
Date: 2026-12-21. Repo checkout `/home/vince/Projects/lev-wt/final` @ `4daac15f`.

## Findings

### EMBER-RELEASE-1 — High — confirmed-by-code / confirmed-by-artifact
**`release publish` creates the GitHub release non-draft; it is public before assets and channel exist**

Evidence:
- `xtask/src/tasks/release/remote.rs:255-266` `create_release_in` runs
  `gh release create <tag> --title --notes-file` with no `--draft` (no `draft` anywhere in
  `xtask/src/tasks/release/*.rs`). A fresh publish therefore publishes an empty release
  immediately; `publish.rs:548-584` `upload()` then fills it asset by asset with
  `gh release upload --clobber` (`remote.rs:278`), `publish.rs:397-403` pushes the channel
  last.
- Live `emberos-3` timeline (gh api): `created_at 2026-12-20T01:52:09Z`,
  `published_at 2026-12-21T12:16:42Z`, first asset `created_at 12:16:45Z`,
  `release.json` asset `12:20:00Z`, channel commit in LevitateOS/releases `12:21:51Z`.
  The release was world-visible before its signed manifest existed. Its tags also targets
  releases-repo commit `36695011` ("Channel stable: emberos 1.1 (serial 2)", same second as
  `created_at`) — the tag `gh` made at creation from then-current `main`, not this release's
  source (see EMBER-RELEASE-7).

Impact: a publish that fails between create and channel-push (sources upload, asset upload,
trust-path, token) leaves a public, empty or partial `emberos-3` that search engines/users
can fetch and that a re-run must `--clobber`-repair in public. The signed channel is not
moved until the end, so installed systems are not poisoned, but "published" ≠ complete for
~5 minutes on the happy path and indefinitely on failure.

Fix: create as draft (`--draft`), upload + `check_assets`, then undraft as the last step
before pushing the channel; refuse to publish a pre-existing non-draft release with this
serial unless `--resume` is explicit.

### EMBER-RELEASE-2 — Medium — confirmed-by-code / confirmed-by-artifact
**Gate→publish binding covers only the ISO SHA-256; the signed files systems actually fetch are not bound to the gate report**

Evidence:
- `xtask/src/tasks/gate.rs:2731-2740` (with `--dir`) and `:2783-2789` (without) match/recheck
  a report by `iso_sha256` only. `report["products"][].files` hashes are never compared at
  publish time.
- `publish.rs:184-205,312-325`: publish then re-hashes whatever is in the folder
  (`fill_manifest`, `release/mod.rs:1114-1147`) and signs it.
- Artifact proof of the resulting orphan: gate report product `release` records
  `release.json = de343a448cc9…`, the published/local `release.json` hashes to
  `4fb7720c27bedfc0…` (publish rewrites it in place, adding `verification`/`keys`). Every
  other product file still matches the report exactly (verified by hashing all
  `products[].files`).

Impact: replacing/corrupting `base.tar.zst`, `boot.tar.zst`, `parts-server.tar.zst`,
`recipes.tar.zst` or `SOURCES.txt` in the folder between gate finish (11:55Z) and publish
(12:14Z) would be signed and channelled without detection — the ISO sha (which does bind the
ISO's internal copies) is the only tripwire, and the standalone archives that `recupdate`
downloads are not the ISO. Also, no artefact records the published `release.json` hash in
the gate report, so the report cannot verify the published manifest bytes.

Fix: in `publish_check`, compare every manifest member file (and `SOURCES.txt`) against
`products[].files`; after signing, append an amended, signed publish receipt (published
`release.json`/`stable.json` hashes) to the report or a `publish.json` in the folder.

### EMBER-RELEASE-3 — Medium — confirmed-by-artifact
**Weekly `sources-check` never checks EmberOS, and its only run ever failed**

Evidence:
- `LevitateOS/sources:.github/workflows/sources-check.yml:42` loops
  `for os in levitateos acornos; do` — `emberos` is absent, contradicting
  `docs/release-engineering.md` §12 ("the store's weekly workflow runs it for every release
  on a channel") and the sources README "Checks" section.
- `gh api repos/LevitateOS/sources/actions/workflows/sources-check.yml/runs` returns exactly
  one run: 2026-12-16, `schedule`, conclusion `failure`, failing in the checkout step
  (submodule probing in the failed log) before any HEAD check. No successful run exists.

Impact: the ongoing safety net that the GPL written offer relies on ("stays there … at least
three years") does not cover any of EmberOS 1.2's 814 mirror URLs, including the two new
`bucket-emberos-3` files (kernel tarball, build tar). Publish-time recheck is HEAD+size
only (`sources.rs:1323-1330` → `check_urls`), so a same-size wrong-bytes mirror file would
also pass; integrity rests on the upload-time store check (`sources.rs:344-369`) and
GitHub's asset digests (verified matching today, see Verified correct).

Fix: add `emberos` to the workflow loop; fix the checkout failure; run it once green for
emberos-3; consider a digest spot-check (GitHub asset `digest` field) in `sources-check`,
not HEAD/size alone.

### EMBER-RELEASE-4 — Medium — confirmed-by-code / confirmed-by-artifact
**Published "tested" runs are labelled "(A/B, desktop)" for a headless server OS**

Evidence:
- GitHub release body for `emberos-3` lists all 7 tested runs as e.g.
  `busybox-reproducible (A/B, desktop)`, identically in
  `docs/website/src/releases/emberos-1.2.json:60-115` (`"flavour": "desktop"` ×7).
- EmberOS `distro.toml`: `desktop = "none"`, "no desktop environment". The corresponding
  gate cells were invoked with the default base flavour (`testing/gate.toml:9-10` defaults;
  lines 39, 64, 73, 76, 77, 84-85, 92 specify no flavour; report cells carry
  `"flavour": "base"`).
- The `desktop` value is hard-coded by the harness for release-product scenarios:
  `testing/install-tests/src/scenarios/uefi.rs:771,783`, `update.rs:251,291`,
  `cold_fetch.rs:149,171` (`Flavour::Desktop`), lands in run manifests, is copied verbatim
  by `release site` (`xtask/src/tasks/release/mod.rs:660`) and rendered by
  `publish.rs:1000-1002`.
- The website sentence (`docs/website/src/lib/releases.ts:181-199`) drops flavour, so the
  web page is not wrong, but it also lists only these 7 scenarios while the notes prose
  claims broader tested coverage (recmcp, updates from 1.0/1.1) proved by other gate cells
  that `tested_from_runs` excludes because they reach the build only via install runs
  (`mod.rs:603-670`).

Impact: the public release record misdescribes what ran; anyone auditing "desktop-tested"
vs the headless product gets a false signal, and the evidence list under-supports the prose
claims in the same document.

Fix: record the scenario's real inputs (mode + product/flavour of the medium actually used)
instead of a hard-coded `Desktop`; for EmberOS render e.g. "release medium" not "desktop";
either widen `tested` derivation or trim prose claims to the listed runs.

### EMBER-RELEASE-5 — Medium — confirmed-by-code / confirmed-by-artifact
**Licence completeness is asserted unconditionally for RPM systems; user-facing copy overclaims**

Evidence:
- `distro/builder/src/licence_files.rs:108`: RPM path returns
  `Outcome { complete: true, gaps: [] }` with no per-package check.
- Internal design doc is honest — `docs/release-engineering.md` §12 "Licence files of the
  RPM systems": 53 packages have no file under `/usr/share/licenses`, 14 source packages
  none at all, 9 ship none (`libacl`, `libattr`, `libbpf`, `sqlite-libs`, `xfsprogs`,
  `zlib-ng-compat`, `basesystem`, `filesystem`, `ca-certificates`); "the image itself
  carries no licence text for those nine".
- Artifact check (this release): 45 of 169 binary names in
  `ember-rpm-lock.rhai` have no `/usr/share/licenses/<name>` in the shipped rootfs
  (many are covered by a sibling source folder, e.g. `systemd`, `coreutils-common`).
- Shipped `/usr/share/doc/levitate/LICENSES.txt:5` claims texts are in `/usr/share/licenses`,
  "one folder for each package"; the website Licenses page says "EmberOS carries each Rocky
  Linux package's license folder directly."

Impact: the in-image and web licence notices — the documents a user/licensor relies on —
state something the project's own audit says is false for a subset of packages. GPL/LGPL
text availability for the nine no-text packages depends on the source store alone.

Fix: harvest or vendor the missing texts for RPM variants (the doc already sketches this),
or correct both texts to say which packages carry no in-image text and where it is instead;
make `check licences` fail when a locked source package has no text anywhere in the image.

### EMBER-RELEASE-6 — Medium — confirmed-by-code / confirmed-by-artifact
**No byte-reproducibility for the ISO (or whole OS); busybox check fell back to the local store**

Evidence:
- No `SOURCE_DATE_EPOCH` handling anywhere in builder/reciso (rg: no hits);
  `tools/reciso/src/iso.rs:13` xorriso flags carry no volume/modification date.
  The harness itself documents the consequence: `testing/install-tests/src/scenarios/mod.rs:1741-1745`
  "Rebuilding identical parts gives a different ISO file (xorriso writes a new volume
  timestamp)". Fingerprints therefore bind a content digest, not the published ISO bytes.
- `docs/release-readiness.md:44` lists "ISO byte-determinism is not a release requirement"
  as a default, while `:327` lists "ISO byte-determinism scope (asked earlier, unanswered)"
  — no settled, user-visible decision; the release notes say only "verify its SHA-512".
- The one reproducibility scenario (`busybox-reproducible`) passed, but its own evidence says
  the build tar came "from the store, not yet published: levitate-build c0f734b9508b"
  (fallback at `busybox_reproducible.rs:108-111`): at gate time (finished 11:55Z) the
  `bucket-emberos-3` mirror copy did not exist yet (uploaded 12:08Z). It proves busybox
  rebuilds identically from local store bytes, not from the published mirror.

Impact: a third party cannot rebuild from `c0f734b9` + pinned sources and obtain the
published ISO/SHA-512; provenance rests on the signed manifest alone. Kernel, base tar and
parts have content-addressed part caching in the builder, but no external rebuild check
exists for them.

Fix: set xorriso volume date from `SOURCE_DATE_EPOCH`/source commit time, normalise erofs
timestamps, and publish the scenario content-digest (or a rebuild receipt) so equivalence is
checkable; re-run `busybox-reproducible` after publish against the mirror (no store fallback)
or record the store-fallback caveat in the notes.

### EMBER-RELEASE-7 — Low — confirmed-by-artifact
**Release tags are unsigned, and the releases-repo tag names the wrong commit**

Evidence:
- `git tag -v emberos-3` in LevitateOS/LevitateOS: annotated tag to `c0f734b9…`,
  "error: no signature found". `xtask/src/tasks/mirror.rs:644` creates it with
  `git tag -a` (no `-s`).
- In LevitateOS/releases, `emberos-3` is a lightweight tag to commit `36695011…`
  ("Channel stable: emberos 1.1 (serial 2)") — created by `gh release create` at
  EMBER-RELEASE-1 time. Same pattern for other serials.

Impact: the superproject tag that names "the source of serial 3" carries no cryptographic
identity; the releases-repo tag of the same name points at an unrelated channel commit,
inviting fetch/checkout mistakes (`git clone --branch emberos-3` on releases gets serial 2's
channel state).

Fix: sign the superproject tag (`git tag -s`, or document why angles are unsigned);
delete/repoint the releases-repo tags or create them explicitly at the channel commit that
names the serial, after the channel push.

### EMBER-RELEASE-8 — Low — confirmed-by-artifact
**Publication infrastructure copy/settings still describe only LevitateOS + AcornOS**

Evidence (live, gh api / raw fetches, 2026-12-21):
- LevitateOS/releases description: "Signed releases of LevitateOS and AcornOS…";
  live `SECURITY.md` (from `docs/releases-repo/SECURITY.md:1`) "holds the release files of
  LevitateOS and AcornOS"; "releases up to 1.1 trust only the release key 2026-11" — stale
  for this 1.2 release.
- LevitateOS/sources: description "LevitateOS and AcornOS source mirrors"; README layout
  lists `rocky10.2--…` and no `rocky10.3--`/`crate--` worlds that emberos-3 actually uses;
  no `SECURITY.md` (404) and PVR `{"enabled":false}` (releases and superproject: enabled).
- LevitateOS/mirror description likewise two-OS only. Homepage null on releases.
- Secret scanning / push protection: `disabled` on releases, sources (and mirror class);
  no branch protection on releases `main` or sources `main` ("Branch not protected");
  wiki+projects enabled on releases.

Impact: users landing on the repos that hold this release's signed files and GPL source get
copy that denies EmberOS exists, a stale trust statement, and no private reporting path on
the sources repo; the channel repo's `main` can be force-pushed without GitHub-side guardrails
(only the publish tool's serial checks stand in the way).

Fix: update descriptions, live SECURITY.md (include EmberOS, current key statement), sources
README layout; enable PVR + a SECURITY.md on sources (or point it at the superproject);
consider branch protection / secret scanning on the three publication repos.

### EMBER-RELEASE-9 — Low — confirmed-by-code / confirmed-by-artifact
**Gate report is an unsigned local file; "gate: pass" glosses one cached cell and two skipped steps**

Evidence:
- Report `20261221T092554Z-c0f734b9508b`: 33 cells `pass`, 1 `cached`
  (`channel-trust`, run `A2clcSY3pSEEV673` from an earlier gate), steps `host checks` and
  `desktop-apps stories` = `skipped` ("not built yet"). `gate.rs:117`
  `ALLOWED_SKIPS` and `:149` `PASSED = ["pass", "cached"]` make this a pass by design;
  signed `release.json` says only `"gate": "pass"`.
- The report lives only in `~/.local/state/levitate-gate/reports/` (unsigned JSON, no hash
  chain); `verification.report` in the signed manifest names an id nobody can fetch
  (not a release asset, not in the repo — rg finds no reference). The published-level
  report (`…123018Z-6a57d389524d`, cold-fetch pass ×2) is likewise local-only and unreferenced
  by any signed artefact.

Impact: third parties cannot inspect the evidence behind `verification.gate=pass`; anyone
with write access to the state dir (same user) could fabricate a passing report with the
public ISO sha. Within the single-operator threat model this is a provenance weakness, not
a remote exploit.

Fix: publish the report (or its hash + cell table) as a release asset or in the repo;
sign or hash-chain reports; record `cached`/`skipped` counts in `verification`.

### EMBER-RELEASE-10 — Low — confirmed-by-code
**Provenance checks prove submodule SHAs exist somewhere, not that they are the pinned gitlinks; builder ignores untracked files**

Evidence:
- `publish.rs:480-492`: each submodule pin is checked only via
  `gh api repos/<slug>/commits/<sha>` (exists on GitHub). It is not compared with the
  gitlink at `source.commit`, nor required reachable from the default branch. (For this
  release the manifest pins do match `c0f734b9`'s gitlinks exactly — verified 25/25 — but
  the code would not catch a mismatch.)
- `distro/builder/src/update_release.rs:132,161`: dirty detection uses
  `--untracked-files=no` (superproject and submodules), with a carve-out only for
  `distro/keys/` (`:139-147`). An untracked file elsewhere present during the build does
  not mark `"dirty": true`. The gate's `git status --porcelain` (`gate.rs:1172-1185`,
  rechecked at `:2295`) does see untracked files at gate start/finish, narrowing the window
  to mid-build-only files.

Fix: compare manifest submodule pins to `git ls-tree <commit>` gitlinks at publish; treat
untracked files under build-input trees (`distro/builder/os-recipes`, `recipes`,
variants) as dirty in `source_facts`.

### EMBER-RELEASE-11 — Low — confirmed-by-code
**Publish does not reject unexpected extra assets on the GitHub release**

Evidence: `publish.rs:587-601` `check_assets` verifies each expected file's size/digest but
never enumerates the release's assets for extras; `upload()` (`:548-584`) replaces same-name
assets (`--clobber`) and never deletes others. (Verified today: emberos-3 has exactly the
8 expected assets — see Verified correct.)

Fix: fail if the asset set differs from the manifest member set (name, size, digest).

### EMBER-RELEASE-12 — Low — confirmed-by-artifact
**`release.json` publishes an empty `base_manifest` placeholder; delta manifest silently absent**

Evidence: `release.json` (and `stable.json`) carry
`"base_manifest": {"sha256": "", "size": 0, "url": ""}` and `"base_segments": []`, and no
`base-manifest.json` exists in the release folder or as an asset. Builder:
`update_release.rs:663-668` `write_base_manifest` no-ops without warning when the receipt
is missing. Current `recupdate` tolerates it (`tools/recupdate/src/fetch.rs:145-152`
requires non-empty url/sha256), but the signed manifest advertises a feature that is not
published, and older readers get a meaningless empty archive object instead of an omitted
field.

Fix: omit `base_manifest`/`base_segments` unless segments are built and uploaded; warn
loudly when the receipt is missing on a release build.

### EMBER-RELEASE-13 — Info — confirmed-by-code (known disclosed limit; handling residual)
**Plain signing key: warning is ephemeral, no artefact records it**

Evidence: signer warns once on stderr (`tools/release-key/src/main.rs:362-366`), xtask
prints an info line (`signer.rs:234-238`); `--allow-plain-key` is in the runbook commands
(`docs/release-runbook.md:182-199`). `docs/release-keys.md:24-27` promised encryption after
the 1.1 publish; serial 3 of 1.2 is still signed from the clear-text
`~/.config/levitate/release.key` (per CONTEXT disclosure). Nothing in the signed manifest
or release body records that this release was signed with a key at rest in clear text;
the warning exists only in a terminal scrollback nobody publishes.

Fix: encrypt per `release-keys.md` before serial 4; until then, record
`"key_at_rest": "plain"` (or a body line) for releases signed that way so the fact survives.

### EMBER-RELEASE-14 — Info — confirmed-by-artifact
**Small integrity/copy inconsistencies**

- `sources.json` says `licences_complete: true`, yet its one `levitate-build` entry has
  `licences: []`, rendered in SOURCES.txt as licence `unknown` — the project's own build
  entry is the single licence-less row of 814.
- `testing/install-tests/src/scenarios/cold_fetch.rs:10`: "Passed for 1.2 serial 3 on
  2026-12-17" — emberos-3 did not exist on Dec 17 (published Dec 21); stale copy from a
  LevitateOS serial.
- `xtask/src/tasks/release/sources.rs:1225`: licence-gap refusal hard-codes
  `distro/variants/acorn/licence-files.toml` in the message for every distro.
- `docs/release-readiness.md` is a 2026-11-18 snapshot (PVR "still off", two-distro scope)
  still presented as current state next to release docs.
- `docs/website` Licenses page says `THIRD-PARTY-LICENSES.txt`/`SOURCES-MIRROR.txt` "are
  added as assets" (1.1-era future tense); emberos-3 assets contain neither (in-image
  notices do exist under `/usr/share/licenses/levitate-tools/`).

Fix: give `levitate-build` its licence (MIT/Apache-2.0 per repo), fix the date, parameterise
the message, date-stamp or retire `release-readiness.md`.

## Verified correct

- **Asset integrity end-to-end.** All `release.json` sha256/size fields match the local
  release folder (base, boot, iso, parts-server, recipes, SOURCES.txt — recomputed);
  GitHub asset digests for emberos-3 match the manifest for all 8 assets; ISO SHA-512
  recomputed = `a6232057…0dd16`, matching the `.sha512` file, the website `releases.json`
  entry and the release body.
- **Signatures.** Independently verified (openssl, raw Ed25519) `release.json` and
  `stable.json` against `2026-11` (`9G114LTUFWh3s/hKJGfg2HPtkQcemxX+baWHA/C0ScE=`), which is
  identical in `distro/keys/release/2026-11.pub`, the manifest `keys`, and the shipped
  image `/usr/share/levitate/release-keys/`. Local `stable.json` is byte-identical to
  `channels/emberos/stable.json` served from LevitateOS/releases; channel expiry is issued
  +45d (2027-02-04) as designed.
- **Source pins.** `source.commit c0f734b9508b…` is on GitHub and an ancestor of
  `origin/master`; the superproject tag `emberos-3` points at it. All 25 manifest submodule
  pins exactly equal the gitlinks at `c0f734b9`; `recipes.revision` = recipes pin
  `6da84356…`, matching `recipes.tar.zst` hash.
- **SOURCES.txt / source store.** 814 rows × 7 tab columns, 7 sections with declared
  counts matching (1+2+356+205+1+109+140), no empty mirror URLs, file hash = manifest
  `sources.sha256`; `sources.json` agrees (`complete: true`, `missing: []`), and the
  publish gate cross-checks the two lists (`sources.rs:1237-1268`). Both `bucket-emberos-3`
  assets exist with GitHub digests matching SOURCES.txt, and `index.tsv` gained their lines.
  Build tar streamed and listed: LICENSES/, distro/builder/os-recipes (+variants), recipes/
  at the release commits (318 entries) — own-programmes source is by tree URL + submodule
  pins, as disclosed.
- **Gate binding (partial).** Every `products[].files` hash in the release gate report
  still matches the folder except the deliberately rewritten `release.json`
  (EMBER-RELEASE-2); `verification` block correctly records gate id, kind `full`, commit
  `c0f734b9`, and `hardware {records: "missing", machines: [intel-server, amd-server],
  reason}`. `--allow-missing-hardware` handling is as documented: gate pass still required,
  existing-but-invalid records still refuse (`gate.rs` `publish_check`), reason is in the
  signed manifest and the notes carry the vm-only/hardware-unverified limits.
- **Website data.** `docs/website/src/data/releases.json` emberos entry (serial 3, date,
  ISO sha512/size/url, parts-server size) matches the signed manifest; live notes page
  shows the same SHA-512 and an accurate tested sentence (flavour dropped there).
- **Mirror.** Spot HEAD of a base-lock RPM object in LevitateOS/mirror returns 200; the
  daily Mirror workflow passed 2026-12-19/20/21. Publish-time mirror gate exists
  (`mirror.rs:593-620`, `publish.rs:249`) with an explicit `--skip-mirror-check` warning.
- **Dirty-tree handling (mostly).** Builder compares source facts at build start and end
  (`update_release.rs:187-192,500-515`); gate re-checks HEAD+status at finish
  (`gate.rs:2295`); untracked files under `distro/keys/` are treated as dirty (the trust-key
  hole was found and fixed in-tree).
- **Publish checks present in code path:** serial exactly channel+1 (or explicit gap flag),
  trust-path check against serial-1 and current bases, signature verification against own
  and currently-trusted keys plus revocation list, test-hooks scan of release media,
  source-gate completeness, read-back of the channel file (`publish.rs` steps 1-9).

## Not checked / limitations

No builds, gates or VM runs executed (read-only audit). ISO byte-reproducibility and the
busybox rebuild were assessed from code + recorded evidence, not by rebuilding. Submodule
remote existence was spot-verified for the superproject; per-submodule GitHub reachability
was verified by pin equality with gitlinks, not by fetching all 25 remotes. Live-site
checks used the public pages/API on 2026-12-21.
