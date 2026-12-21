# Release truth / cross-artifact consistency lens — EmberOS 1.2 serial 3

- Reviewer: release-truth lens (one of three full-context lens reviewers).
- Date: 2026-12-21. Read-only: no build, gate, VM, install, publish, commit or artifact mutation; no private key, token or credential content read.
- Inputs read in full: all 21 corpus parts (consolidated audit, DeepSeek review report, 20 raw reports, 20 reviews), every context file, `grand-adjudication.md`, `canonical-backlog.md`, the repository at `/home/vince/Projects/lev-wt/final` (HEAD `c1d808bf`), the signed release folder `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`, and both gate reports (`20261221T092554Z-c0f734b9508b`, `20261221T123018Z-6a57d389524d`).
- Confidence marks: **[A]** confirmed-by-artifact · **[C]** confirmed-by-code · **[L]** confirmed-live (read-only GitHub/website GET) · **[R]** needs-runtime · **[HW]** needs-hardware · **[H]** needs-host (not verifiable from here) · **[O]** owner decision.

## 1. Verdict

The signed release is authentic and internally consistent. I recomputed every manifest-named file, verified both Ed25519 signatures against both the committed and the shipped key, and matched the published GitHub assets and the live channel byte-for-byte; I found **no mismatch between the signed manifest and what is published**. The 25 submodule pins equal the gitlinks at `c0f734b9`; the release gate report is exactly the release-level matrix for Ember (34 cells = 33 pass + 1 cached) at `c0f734b9` with `dirty:false` and no overrides; `SOURCES.txt` has 814 rows, all mirrored under `LevitateOS/sources`, and the two new `bucket-emberos-3` assets exist with the listed digests.

What is **not** supported is the release *record* around those artifacts:

1. The unqualified "first production release" label and the absence of a public plain-key limit (the signing key is a clear-text file with no root key or revocation). **[A][L]**
2. Several public claims outrun the gate: "1.2 adds automated coverage for all of [recmcp, web console, backup and updates]" (there is no recweb cell and no backup scenario), "updates … through the signed release channel are tested" (the update cells use a throwaway key and skip revocation), default server groups "survive the update" (not asserted), and the 7 published "tested" runs are labelled "desktop" on a headless server. **[A][C]**
3. Publication provenance is weaker than the story: the GitHub release is public before assets and channel exist, the releases-repo tag names the *previous* serial, the gate→publish binding covers only the ISO SHA-256, and the published-level gate is at a different commit with fingerprints that record no ISO/serial/part digest. **[A][L]**
4. The `ssh infra` copy required by the runbook has no record and is not covered by the audit. **[H]**

The Grand Adjudicator's release rows are mostly accurate, but it contains two numeric errors and leaves two adjudicated release-record findings (RELEASE-4, DOCS-5) with no canonical row or backlog entry (§4).

## 2. Independently verified release facts (all consistent)

| Claim | How checked | Result |
|---|---|---|
| `release.json` base/boot/iso/parts/recipes/sources sha256 + size | `sha256sum`/`stat` in the release folder | All match exactly (base `a2bc9522…`, boot `05f9828c…`, ISO `ef87067b…`, parts `e48ea539…`, recipes `8c5cb576…`, SOURCES `259436ea…`) **[A]** |
| ISO SHA-512 in website data and release body | `sha512sum emberos-x86_64.iso` | `a6232057…0dd16`, matches `docs/website/src/data/releases.json`, the `.sha512` sidecar and the body **[A][L]** |
| `release.json` and `stable.json` signatures | Python `cryptography` Ed25519 verify against `distro/keys/release/2026-11.pub` | Both verify (64-byte sigs, 89-byte files) **[A]** |
| Shipped trust key is the committed key, continuous over serials | `tar -xOf base.tar.zst usr/share/levitate/release-keys/2026-11.pub` for serial 3 and releases-cache 1/2 | Identical to `distro/keys/release/2026-11.pub` (`af22e4bf…`); only `2026-11.pub` ships; no `*.root.pub` **[A]** |
| `stable.json` = `release.json` + channel | JSON field diff | Only `channel` differs; `issued 2026-12-21T12:14:23Z`, `expires 2027-02-04T12:14:23Z` (exactly 45 days) **[A]** |
| Live channel equals the local signed channel | `curl raw…/channels/emberos/stable.json[.sig]` | Byte-identical (`4bd611e1…` / sig `3115b0b1…`) **[L]** |
| GitHub assets match the manifest | `gh api repos/LevitateOS/releases/releases/tags/emberos-3` | Exactly 8 assets; every digest/size matches the local files and manifest fields; `release.json` asset `4fb7720c…`, `.sig` `5c0d9bbe…` **[L]** |
| Submodule pins = gitlinks | `git ls-tree -r c0f734b9` vs `release.json source.submodules` | 25/25 equal; `source.dirty:false`; `c0f734b9` is an ancestor of `origin/master` **[A]** |
| Superproject tag | `git cat-file -p emberos-3`, `git tag -v` | Annotated, **unsigned**, points at `c0f734b9` (matches the audit) **[A]** |
| Release gate is exactly the release matrix | Expanded `testing/gate.toml` levels for `ember` and compared tuples with the report | 34/34 cells, none missing/extra; 33 pass + 1 cached (`channel-trust`); level `release`, kind `full`, `passed:true`, commit `c0f734b9`, no overrides; steps `host checks`/`desktop-apps stories` skipped **[A]** |
| Gate products still match the release folder | Recomputed every `products[].files` hash | 24 products/files groups match; only `release.json` differs (`de343a44…` at gate vs published `4fb7720c…`), as publish rewrites it **[A]** |
| Cached channel-trust is the earlier run | Run manifest `A2clcSY3pSEEV673` | Same fingerprint, finished `07:26:31Z`, before gate start `09:25:54Z` **[A]** |
| `SOURCES.txt` structure and mirror | Parsed the file | 814 seven-column rows; sections 1+2+356+205+1+109+140; 814/814 mirror URLs under `github.com/LevitateOS/sources`, none empty **[A]** |
| New source-store assets | `gh api repos/LevitateOS/sources/releases/tags/bucket-emberos-3`; `curl index.tsv` | Kernel and build-tar assets exist with digests matching `SOURCES.txt`; both lines are in `index.tsv` **[L]** |
| Sources collection is complete | `release.json sources.sha256`; `sources.json` | 814 entries, `complete:true`, `missing:[]`, superproject/recipes pins match the manifest **[A]** |
| Website download data | Compared `releases.json` to the signed manifest | serial 3, version 1.2, date, ISO sha512/size/url, parts size, notes URL all match; live page shows the same SHA-512 and notes URL returns 200 **[A][L]** |
| Published "tested" runs exist and timestamps are real | Mapped each run id to its run manifest | All 7 manifest `finished_at_utc` equal the notes; every run's `inputs` lead to release run `A2cvRiaBjU95lOUI` **[A]** |
| Licence-folder gap | Listed `base.tar.zst` (21,698 entries) and parsed the 169-row Rocky lock | 45 of 169 lock names have no `/usr/share/licenses/<name>` directory (matches review 14) **[A]** |

Release-product contents also check out: `release-set.json` (`058e5141…`) lists the shipped EROFS/kernel/initramfs hashes, and the kernel (`ff8201af…`) and initramfs (`13eb1ef5…`) equal the gate product entries.

## 3. Release claims that are not supported (mismatches found)

### 3.1 Public record and limits

- **R-01 "First production release" is unqualified where repeated. [A][L]** `DownloadPage.astro:103` (live hero), `variants.ts:73` (compare data), the live notes H1 "EmberOS 1.2 (production release)", `SECURITY.md:5`, `support-policy.md:9`, `05-emberos.ts:10`. The home page *is* qualified (`EmberHomePage.astro:33`, ", tested in virtual machines so far"). Grand Adjudicator S-01 Medium; I would keep Medium–High: the page a user downloads from carries the label without the VM/no-hardware/no-root-key qualification. **[O]** on wording.
- **R-02 No public limit records the plain release key. [A]** `limits.json` has no plain-key id; `emberos-1.2.json:47-57` lists nine limits, none for key custody; `SECURITY.md:31` does disclose it; `release.json keys` has only `2026-11` and no root key. `ReleaseNotesPage.astro:112` tells users the signature proves origin with no custody caveat. Grand Adjudicator T-01 High, S-01/S-02.
- **R-03 "1.2 adds automated coverage for all of them" is false for the web console and thin for backup. [A]** `emberos-1.2.json:24`; the 34-cell report has no recweb cell (only `test-installed-boot.sh:95-97` config checks) and no backup scenario (only the nmcli-gated `/var/tmp` roundtrip at `:89,98-110`), and recmcp is one mutable one-root cell. Raw BACKUP-5, WEB-2, GATE-7; Grand Adjudicator W-05, M-11, G-07. This is the notes sentence itself, which no canonical row states.
- **R-04 "Updates … through the signed release channel are tested" uses a test channel. [C]** `release_channel.rs:205-212` points the guest at a per-run throwaway key with `RECUPDATE_SKIP_REVOCATION_CHECK=1`; the production channel is used to fetch the *source* 1.0/1.1 releases, not to verify the target in a guest update. Grand Adjudicator G-10.
- **R-05 Tested runs are labelled "desktop" on a headless OS. [A]** All 7 entries in `emberos-1.2.json:60-110` and the live release body say "(A/B, desktop)" etc., from run manifests `flavour:"desktop"` hard-coded in `cold_fetch.rs:149,171`, `update.rs:251,291`, `uefi.rs:771,783`. In the gate report, **8** cells have cell `flavour:base` but fingerprint `flavour:desktop` (the seven tested scenarios plus `desktop-boot`), showing the mismatch is systematic. Raw RELEASE-4; adjudicated Low but **not in the backlog**.
- **R-06 Boot-option migration is disclosed only in the notes, and singularly. [C]** Updates copy the booted options (`recab/boot.rs:653-682`, `recupdate/boot.rs:432-437`); an A/B slot has three entries × two slots = six files, while `emberos-1.2.json:45` says "the entry's `options` line"; `08-updating.ts` is silent. Also `emberos-1.2.json:14` "Installed systems boot with lockdown=integrity by default" is false after any update. Grand Adjudicator A-07 plus its §8 addition.
- **R-07 Licence copy overclaims. [A]** `sources.json` says `licences_complete:true` while its own `levitate-build` entry has `licences:[]`; in-image `LICENSES.txt` says texts are "one folder for each package" though 45/169 lock names have none; the website says `THIRD-PARTY-LICENSES.txt`/`SOURCES-MIRROR.txt` "are added as assets" though `emberos-3` has neither. Grand Adjudicator T-15, RELEASE-14.
- **R-08 "Every release asset is cryptographically signed" is false. [A]** `ReleaseNotesPage.astro:112`; of the 8 assets only `release.json` has a `.sig`; `stable.json` is not an asset at all (channel-only), and the ISO/archives carry hashes inside the signed manifest, not signatures. Found by review 16 as a missed finding but **absent from the Grand Adjudicator's ledger and backlog**.
- **R-09 Privacy page and `check = off` wording. [C]** The revocation-fetch sentence is false on every 1.2 base (no root key: `trust.rs:376-381` never fetches the list), and `08-updating.ts:45` warns that `check = off` may be rewritten although `/etc/recupdate.conf` survives. Raw DOCS-5; adjudicated in Grand Adjudication §3 but **no canonical row or backlog entry**.
- **R-10 Post-update firewall never asserted. [C]** No update cell checks 9090/zone state. The raw "stock 1.1 stays open" mechanism is corrected: `git -C recipes show 7d74565^:firewall.rhai` really opened 9090 for Ember, and apply-release replaces changed groups, so stock 1.1 should close; an admin-edited `public.xml` in the shared upper persists. Grand Adjudicator N-02 Low/Medium.
- **R-11 Limits marked fixed in 1.2 while the behaviour is only partly covered. [A]** `web-console-unverified`, `recmcp-unverified`, `backup-unavailable` all have `fixed_in.emberos:"1.2"` in `limits.json`, but recweb has no end-to-end test, recmcp one mutable cell, backup no scenario. Review 11 (M-16); the Grand Adjudicator does not give this its own row.
- **R-12 `no-revocation` is scoped to EmberOS only. [A]** `limits.json` `os:["emberos"]`, yet LevitateOS/AcornOS 1.2 bases likewise carry no root key. Grand Adjudicator contradiction #30 ("outside Ember scope but inconsistent"). **[O]**
- **R-13 Stale `update-untested` text. [A]** `limits.json` still says "Updating EmberOS has not been tested yet, including from 1.0 to 1.1" while `fixed_in.emberos` is 1.2. Grand Adjudicator §8 lists it; no backlog row.
- **R-14 `no-mac` contains a false mechanism claim. [C]** "Landlock confines Recipe's sandboxed programs" (no Landlock in `tools/recipe/src`), and "services run with systemd limits" is undercut by unsandboxed sshd/auditd/own units. Grand Adjudicator M-06/M-01.

### 3.2 Publication provenance

- **P-01 Non-draft release before assets and channel. [L]** `remote.rs:255-266` runs `gh release create` with no `--draft`; live `emberos-3`: `published_at 12:16:42Z`, first asset `12:16:45Z`, `release.json` `12:20:00Z`, channel commit `12:21:51Z`. Grand Adjudicator T-11 Medium.
- **P-02 Releases-repo tag names the previous serial. [L]** `refs/tags/emberos-3` → `36695011` ("Channel stable: emberos 1.1 (serial 2)"); `main` → `ec5e8050` ("… 1.2 (serial 3)", 12:21:51Z). The superproject tag is unsigned (`git tag -v` → "no signature found"; `mirror.rs:641-646` uses `git tag -a`). Grand Adjudicator T-04.
- **P-03 Gate→publish binds only the ISO SHA-256. [A]** 24 of 25 release-product file hashes still match; only `release.json` changed (`de343a44…` → `4fb7720c…`), and publish re-hashes and signs whatever is in the folder. `gate.rs` matches reports by `iso_sha256` only. Grand Adjudicator T-12.
- **P-04 The gate report is unsigned and local, and a cached cell counts as pass. [A]** No ledger entry exists (`testing/verification/` has only README), `verification.report` names a file nobody can fetch, `gate.rs:149` accepts `cached`, and two steps are skipped. Grand Adjudicator T-18 Low.
- **P-05 Published-level gate is at a different commit and records no digest. [A]** Report `20261221T123018Z-6a57d389524d` ran at `6a57d389`, four commits after `c0f734b9`; the diff is docs-only (`docs/ai-accounts.md`, `docs/website` pointer), not test code. Its two cold-fetch run manifests carry no serial/ISO/part digest, only `flavour:base` and evidence text "emberos-3 (1.2)". The scenario itself does verify the live channel, ISO and parts in-process (`cold_fetch.rs:107-134`), so the gap is recorded binding, not runtime verification. It is also not a publish precondition. Grand Adjudicator T-18 + residual "cold-fetch digest binding".
- **P-06 Weekly `sources-check` omits EmberOS and its only run failed. [L]** Live workflow loops `levitateos acornos`; `gh api` shows exactly one run (2026-12-16, schedule, failure). Review 14 corrected the audit's checkout-failure cause; the local template is `docs/sources-repo/.github/workflows/sources-check.yml:42`. Grand Adjudicator T-13.
- **P-07 Infra copy unverified. [H][O]** The runbook (step 10) requires replacing `ssh infra:~/Downloads/<os>-<version>/` with the published assets, verifying sizes/digests and the ISO SHA-512 against website data, "and record what was checked". No such record exists in the repo, the release folder or the corpus, and the audit never examines it. I cannot access `infra` read-only from here. This is a provenance gap, not a proven mismatch.

### 3.3 Source / mirror / licence

- **S-01 140 Rocky 10.3 SRPMs are listed under `[fedora-source-packages]`. [A]** All 140 rows have `dl.rockylinux.org` upstream URLs; `source_mirror/fedora.rs:205-239` assigns the Fedora group even for the Rocky world. Review 14 missed finding; Grand Adjudicator RELEASE-14 (Low theme), no backlog row.
- **S-02 `backup` and `web-console` are not in the mirror allow list. [A]** `distro/mirror.toml` `allow` lacks both; their inline `SOURCES` (`backup.rhai:78-92`, `web-console.rhai:60-62`) are not mirrored, so mirror fallback cannot work for two default server groups (availability only; hashes still protect integrity). Review 12 RECIPE-12, not in the raw corpus.
- **S-03 The `[rocky-runtime-source-packages]` section pins Rocky 10.2 vault SRPMs. [A]** 109 rows from `vault/rocky/10.2` while the OS is 10.3. I checked whether this leaves shipped binaries uncovered: 78 of the 108 names also have 10.3 rows, and the remaining names are build-runtime tools (git, rpm, dnf, make, binutils, kernel scripts) that are not in the shipped 169-package lock. So this is the build-runtime world, not a source gap for the shipped system; no document explains it and a licence auditor could mistake it for shipped packages. Observation only, Low.
- **S-04 The source store has no EmberOS coverage in its weekly check (P-06); the two new bucket assets and index lines are correct [L].**

## 4. Corrections to the audit, the DeepSeek review and the Grand Adjudicator

- **C-01 Fabricated contradiction (Grand Adjudicator §4 #1). [A]** The matrix says "Audit method: 92 Medium | Audit §Medium intro: 'all 94 Medium findings'". No "94 Medium" exists anywhere in the corpus: the method says 92 (`part-01.md:19`) and the appendix intro says "all **92** Medium findings" (`part-01.md:422`). The correct total is 221 = 1+27+92+91+10. This row should be removed (it is a false disagreement).
- **C-02 Severity arithmetic (Grand Adjudicator §1). [A]** "The 28 Critical/High raw IDs collapse into 10 canonical High root causes … the other 14 are merged into those or adjudicated down to Medium" does not reconcile. Mapping all 28 raw C/H IDs: 20 appear in the 10 High rows (including CHAIN-2 split across P-01/P-02) and 8 are adjudicated down to Medium (MAC-1, AUDIT-1, BACKUP-1, BACKUP-2, RELEASE-1, GATE-1, GATE-2, DOCS-1 → M-01, D-01, W-01, W-02, T-11, G-01, G-02, S-01). "14" matches neither count. The count of 10 canonical High rows is right.
- **C-03 Ledger traceability. [A]** Two adjudicated release-record findings appear only in the §3 review table and in neither the canonical ledger nor the backlog: **RELEASE-4** (tested runs labelled desktop) and **DOCS-5** (privacy page). **RELEASE-TRUST-5** (test env overrides in root paths) appears nowhere in either output. **BACKUP-3** appears only in backlog W-03. The GA's phrase "The Medium tables give every material root cause" is therefore not exactly true; these are Low/Medium, but they have no owner.
- **C-04 Published-gate commit. [A]** Grand Adjudicator T-18 does not state that the published report's commit differs from the release source; it is a docs-only descendant. Worth adding to T-18's evidence so the commit is not later mistaken for a product difference.
- **C-05 Flavour metadata. [A]** The Grand Adjudicator adjudicates RELEASE-4 Low but does not note that 8 gate cells mix cell `flavour:base` with fingerprint `flavour:desktop`; that is the mechanism behind the bad public labels and belongs in the RELEASE-4/T-? evidence.
- **C-06 `cold_fetch.rs:6` date. [L]** The Grand Adjudicator's correction is right: "Passed for 1.2 serial 3 on 2026-12-17" is consistent with LevitateOS 1.2 serial 3 (`levitateos-3` published 2026-12-17T05:51:34Z), not a false EmberOS claim. The residual defect is only that a shared file gives no OS name. Review 14's correction stands.
- **C-07 "All 8 assets match the manifest" is imprecise. [A]** Six assets are named in `release.json`; `release.json` itself and `release.json.sig` cannot be (the manifest cannot name its own hash). They match the local signed files and the live digests, which is what was meant.
- **C-08 Review 08 is stale on "zero world-writable". [A]** The Grand Adjudicator is right that the consolidated text already says "only the standard sticky world-writable /tmp and /var/tmp"; the literal "zero" error is in the raw MAC report only.
- **C-09 Review 18's CRYPTO-9 correction is right. [L]** `LevitateOS/releases` has no `.github/workflows` (API 404) while `docs/release-keys.md:222-224` says a weekly expiry workflow exists; the local template is not deployed.
- **C-10 `channel-trust.rs:738-753` asserts `revocations == "checked"` with no root key [C]**, so T-02's fix must change that test; the Grand Adjudicator says this in T-02.

## 5. Where the corpus is right (spot-checked)

- Artifact integrity, signature validity, channel equality, asset digests, serial-downgrade rules, parts hash-before-merge, the 25/25 submodule pins, the 34-cell matrix, the cached cell, the skipped steps, the gate product hashes (except release.json), and the cold-fetch scenario's substantive checks. **[A][L]**
- The kernel freshness gate exists and is called by build and gate (`xtask/src/tasks/latest.rs:171,650`; `fresh.rs:16`; `build.rs:17,20,39`; `gate.rs:1332`), so KERN-9 is refuted. **[C]**
- The hardware waiver is narrow in code (`gate.rs:2697-2700,2883-2904`): only `Missing` is waived, present-but-failed lines still refuse; the hollow-record weakness is separate (records are validated only line-by-line against themselves, `:3140-3165`). **[C]**
- `release-readiness.md:44` does record ISO byte-determinism as a default (not a requirement), so T-16's owner-accepted status is accurate. **[A]**
- The `base_manifest` diagnosis is exact: the shipped receipt's `packages.base.files` is a 21,621-row list and `write_base_manifest` (`update_release.rs:660-680`) requires an object, returning `Ok(())` silently; xtask has no consumer. **[A]**

## 6. Coverage gaps and residual unknowns

| Gap | Status | What would close it |
|---|---|---|
| `ssh infra` release copy matches the published assets | **[H]** no record; not audited | Runbook step 10 record (sizes, manifest digests, ISO SHA-512 vs website) filed with the release |
| The shipped release ISO's installed system never runs the installed-boot checks | **[R]** Grand Adjudicator G-14 | Installed-boot cell against the release product, or run the script in cold-fetch |
| Real server hardware records (intel-server, amd-server) | **[HW]** disclosed missing | Filled checklists + collector reports |
| ISO byte-reproducibility / third-party rebuild | **[R]** owner accepted non-determinism | SOURCE_DATE_EPOCH in xorriso/FAT, or publish a rebuild receipt |
| Whether cold-fetch ran against exactly the published ISO | **[A]** verified in-process, not recorded | Serial + ISO/parts digests in the fingerprint or evidence |
| Encrypted update, power-loss, disk-full, recweb end-to-end | **[R]** gate gaps | The scenarios in the backlog |

## 7. Highest-value release-truth actions

1. Add a public `plain-key` limit and qualify "production release" everywhere it is repeated (download hero, compare page, notes H1/meta, SECURITY.md, support policy). **[O]**
2. Make the public release record match the gate: "adds automated coverage" per item, "tested through the signed channel" (throwaway key), default-group survival, the six boot-entry files, and the real flavour of tested runs. **[C]**
3. Bind publish to every published file, create the GitHub release as a draft, and move the releases-repo tag after the channel push. **[C]**
4. Record the published-level gate's serial and ISO/part digests, and publish both gate reports (or their signed hashes) with the release. **[A]**
5. Fix the `trusted`-zone firewall docs, the licence/source copy, and the privacy/channel/Updating pages; give RELEASE-4, DOCS-5, TRUST-5 and the `update-untested` text owners in the backlog. **[C]**
