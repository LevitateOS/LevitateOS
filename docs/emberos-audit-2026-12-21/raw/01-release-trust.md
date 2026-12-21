# EmberOS 1.2 serial 3 — release artifacts, signatures, channel trust (Auditor 01)

Scope: `release.json`/`stable.json` (+ `.sig`) of serial 3, `recupdate` trust logic
(`tools/recupdate` pin `490262720c1a…`, identical in build pin `c0f734b9` and checkout `4daac15f`),
root-key/revocation handling, trust path serial 1→2→3, expiry/serial checks, key rotation,
GitHub release `emberos-3` metadata vs manifest, mirror/parts trust in `fetch`/`fetch-parts`.
Date: 2026-12-21. Method: read-only source + artifact inspection; independent Ed25519
verification (python `cryptography`) against the public key extracted from shipped
`base.tar.zst`; `gh api` GETs; raw.githubusercontent GETs. No private key material was read.

Local artifacts audited:
`/home/vince/Projects/lev-wt/final/.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`
(cache copies under `.artifacts/releases-cache/emberos-{1,2,3}/`).

---

## EMBER-RELEASE-TRUST-1 — No root key exists anywhere; the sole release key is irrevocable on every shipped system

- Severity: High
- Confidence: confirmed-by-artifact + confirmed-by-code
- Evidence:
  - Shipped bases serial 1, 2, 3 (`base.tar.zst` in releases-cache / release folder):
    `usr/share/levitate/release-keys/` contains exactly one file, `2026-11.pub` (45 bytes) —
    no `*.root.pub`, no `revoked.json` floor (tar stream listing/extraction of the public key).
  - Committed keys: `git ls-files distro/keys/release/` → only `2026-11.pub` + `README.md`;
    README admits it (`distro/keys/release/README.md:23-24`).
  - `channels/revoked.json` and `.sig` on `LevitateOS/releases@main`: HTTP 404 (curl GET).
  - recupdate: with no root key, `checked=true` and no list can ever count
    (`tools/recupdate/src/trust.rs:376-381`); floor copy in builder is optional and silent
    when absent (`distro/builder/src/recipe/tools.rs:1542`, warning only when zero keys at
    `:1332-1337`); publisher treats missing list as empty (`xtask/src/tasks/release/publish.rs:61-64`);
    `release revoke --publish` requires a committed root key (`xtask/src/tasks/release/mod.rs:161-164`)
    — inoperable today.
  - Key files carry no validity period (`trust.rs:96-132`: bare 32-byte Ed25519, name only).
- Impact / attack path: one key (`2026-11`, disclosed still clear-text) is the update root for
  1.0, 1.1 and 1.2 systems alike — the publisher's own trust-path check guarantees serial 3
  verifies with serial 1's keys. If that key leaks, forged releases are accepted by every
  EmberOS system ever shipped and **cannot be withdrawn**: no root exists to sign a revocation
  list, and the future root-bearing release the website limit points to
  (`docs/website/src/releases/limits.json`, `no-revocation`: "until you update to a release
  that carries one") must itself be signed by `2026-11` — the very key it exists to distrust.
  An attacker who leaks it first signs the "rescue" release carrying their own root key.
  The disclosed limit text is accurate but understates this bootstrap deadlock; no
  build/publish/gate step refuses or even warns beyond that text.
- Recommended fix: create the root key offline now and ship `<name>.root.pub` in the next base
  even with an empty (serial-1, root-signed) revocation floor, so the machinery is armed before
  any incident; publish `channels/revoked.json` (empty list) so the 404 fail-closed path is
  exercised; refuse publish when `distro/keys/release/` has no root key or record it as a
  release-level gate limit; give release keys an expiry/rotation cadence (the `resign`/
  bridge machinery in `xtask/src/tasks/release/resign.rs` already supports overlap).

## EMBER-RELEASE-TRUST-2 — `recupdate check` reports `revocations: "checked"` when no revocation check was possible

- Severity: Medium
- Confidence: confirmed-by-code
- Evidence: `Trust::revocations()` maps `checked→"checked"` (`trust.rs:214-220`); the no-root
  branch sets `checked=true` without fetching anything (`trust.rs:376-381`); `check` JSON copies
  it verbatim (`tools/recupdate/src/check.rs:183-184`) with `list_date: "none (no list known)"`;
  the human-readable warning prints only when the value is `"unchecked"` (`check.rs:304-309`);
  `fetch`/`apply` (`Need::Required`) accept this as a satisfied revocation check
  (`trust.rs:490-506` only bails when `!checked`).
- Impact: every serial 1–3 system reports revocations "checked" while the signer is in fact
  irrevocable (finding 1). EmberOS is administered by an agent reading `check --json`
  (product premise): automation gating on `revocations=="checked"` is void, and the one
  machine-readable assurance field affirmatively misstates the security state. The explanatory
  note exists in `revocation_list.notes`, but the headline field contradicts it.
- Recommended fix: report a distinct state (e.g. `"no-root-key"`) when no `*.root.pub` is
  carried, keep `"unchecked"` semantics honest, and make the human line say a withdrawn key
  cannot be refused on this base.

## EMBER-RELEASE-TRUST-3 — Expired/replayed channel is accepted indefinitely (freeze attack); "up to date" still reported

- Severity: Medium
- Confidence: confirmed-by-code + confirmed-by-artifact
- Evidence: `stable.json` channel: issued `2026-12-21T12:14:23Z`, expires `2027-02-04T12:14:23Z`
  (45-day lifetime, `xtask/src/tasks/release/mod.rs:62,309-316`; refresh is manual,
  `docs/release-runbook.md:348`). Freshness is explicitly warn-only (`trust.rs:521`
  "A warning, never a refusal"; `:620-661`); `fetch` prints and proceeds
  (`tools/recupdate/src/fetch.rs:75-82`); `apply` same (`src/apply.rs:127-137,330`).
  `check` reports `available:null` → "up to date" for equal serial + complete
  (`check.rs:158-171,346-350`) with staleness only as one stdout line / `channel.stale`.
  Rollback-to-older-`issued` detection depends on `<state>/channel-seen.json` written by root
  runs; unprivileged `check` writes fail silently (`trust.rs:649-651`).
- Impact: after 2027-02-04 — or immediately, for anyone controlling/replaying the channel
  host — the last signed channel (this serial 3) can be served forever: serial ≤2 victims
  never learn of a security-fix serial 4; serial 3 victims are told "up to date" against a
  dead channel. `release status` exits 1 below 10 days left (`mod.rs:152-154`) but nothing
  monitors it; if refresh cadence lapses (dormant project, lost signer passphrases) every
  system is permanently stale-warned but keeps installing the replayed release.
- Recommended fix: after a grace period past `expires`, refuse `fetch`/`apply` from an
  expired channel (check may still report); surface staleness as an error state in
  `available.json`, not only a notification reason; automate/alarm the 45-day `release refresh`.

## EMBER-RELEASE-TRUST-4 — GitHub tag `emberos-3` in `LevitateOS/releases` does not identify serial 3

- Severity: Medium
- Confidence: confirmed-by-artifact
- Evidence: `gh api repos/LevitateOS/releases/git/ref/tags/emberos-3` → commit
  `366950115211…` whose message is "Channel stable: emberos 1.1 (serial 2)" (2026-12-20);
  `raw.githubusercontent.com/LevitateOS/releases/emberos-3/channels/emberos/stable.json`
  names version 1.1 serial 2. Channel history: serial 3 push is `ec5e8050d`
  (2026-12-21T12:21:51Z). Same pattern for `emberos-2` (at-tag stable = serial 1).
  Cause: publish creates the GitHub release (tag created at `main` HEAD, i.e. the *previous*
  channel) in the upload step, pushes the channel afterwards (`publish.rs:382-403`), and its
  "tag" step (`publish.rs:405`; `xtask/src/tasks/mirror.rs:625-658`) tags/pushes only in the
  superproject (tag `emberos-3` there → annotated `eba7be59…` → source `c0f734b9`) — the
  releases-repo ref is never moved. Release `target_commitish` is `"main"`.
- Impact: recupdate is unaffected (reads `main` channel + asset URLs by tag name), but
  provenance is wrong: cloning/auditing the releases repo at `emberos-3` yields serial 2's
  channel state; any external verifier pinning "tag emberos-3" gets the previous release's
  trust anchor. Systematically one release behind, so it will mislead every future audit.
- Recommended fix: after channel push + read-back, force-update `refs/tags/<os>-<serial>` in
  the releases repo to the channel commit (or create the release with `target_commitish` set
  to that commit), and add an at-tag serial check to the read-back step.

## EMBER-RELEASE-TRUST-5 — Test/env overrides remain live in root update paths (`RECUPDATE_KEYS_DIR` etc.)

- Severity: Medium
- Confidence: confirmed-by-code (mechanism); needs-runtime (no exploitable path found on Ember today)
- Evidence: `recupdate` honors env in all paths incl. root `fetch`/`apply`:
  `RECUPDATE_SKIP_REVOCATION_CHECK`, `RECUPDATE_TRUST_REVOKED_KEY` (`trust.rs:49-63`),
  `RECUPDATE_KEYS_DIR` (`trust.rs:84-86`), `RECUPDATE_CHANNEL_URL` (`release.rs:248-252`),
  `RECUPDATE_RELEASE_FILE` (`release.rs:226`), `RECUPDATE_CACHE_DIR` (`fetch.rs:13-15`,
  `release.rs:401-412`). `recab` spawns `recupdate` with inherited environment, removing only
  its lock fd (`tools/recab/src/update.rs:417-467`). No scrubbing anywhere in the spawn chain.
- Impact: if any root invoker forwards an unprivileged user's environment (sudo `env_keep`,
  a future web-console/GUI action, SSH forced command), `RECUPDATE_KEYS_DIR=<attacker dir>`
  substitutes the entire trust root → attacker-signed release installed as root; `…_SKIP_…`
  silently disables the (already absent, finding 1) revocation gate. Today Ember is headless
  and recab runs from a root shell (sudo's default `env_reset` strips these), so no concrete
  path was found — but the mechanism is one wrapper away from privilege escalation, and the
  overrides are documented as "(tests)".
- Recommended fix: `recab` should `env_remove` every `RECUPDATE_*` except the cache dir it
  deliberately shares (`update.rs:42-43,492-494`) when spawning recupdate; recupdate should
  ignore URL/key/skip overrides when euid==0 unless the equivalent CLI flag was given.

## EMBER-RELEASE-TRUST-6 — Resume path lacks a serial-vs-installed invariant; intent record is unsigned

- Severity: Low
- Confidence: confirmed-by-code
- Evidence: fresh `apply` enforces `serial >= installed` and equal-serial rules
  (`apply.rs:332-352`), but the interrupted-apply resume (`apply.rs:244-267`) only checks the
  fetched manifest's serial equals the intent record's — `load_fetched` documents "No serial
  check" (`release.rs:513-517`). The intent itself is unsigned JSON with an arbitrary
  `folder` path (`apply.rs:37-46`). Offline trust on resume is floor+remembered only
  (`trust.rs:374-375`), and with no root (finding 1) the withdrawn set is always empty.
- Impact: a stale intent surviving an out-of-band move to a newer release (or a forged intent
  placed by anything able to write `/var/lib/recupdate`) makes `apply` resume by running
  Recipe on an *older* signed release folder and installing its kernel as default — a
  downgrade the fresh path explicitly refuses. Practical precondition is state-dir write
  (root) or unusual admin sequencing, hence Low; signatures still gate content to genuine
  past releases.
- Recommended fix: on resume require `manifest.serial >= installed.serial` (allow `==` for the
  Recipe-already-finished case at `apply.rs:360-371`) and bail naming the intent otherwise;
  optionally bind the intent to the folder manifest's SHA-256.

## EMBER-RELEASE-TRUST-7 — "Is the installed release complete?" fails open; broken Recipe ⇒ "up to date"

- Severity: Low
- Confidence: confirmed-by-code
- Evidence: `state()` maps any failure of `recipe --system release-state` (missing binary,
  error, schema/serial mismatch) to `unfinished=[]`, `complete=true` with only a stderr line
  (`release.rs:325-362`). Consequences: partly-installed systems lose the offline
  cached-release finish path (`load_next` requires non-empty `unfinished`,
  `release.rs:373-396`), lose same-serial refetch permission (`fetch.rs:65`), and `check`
  reports up-to-date (`check.rs:167-171`).
- Impact: a damaged/mismatched Recipe turns an unfinished update into a silent dead end that
  reports health — the exact state the unfinished machinery exists to surface. Integrity of
  the "complete" claim rests on an unrelated binary's exit status.
- Recommended fix: tri-state (complete / unfinished / unknown); `unknown` must not produce
  "up to date" nor block the cached-finish path.

## EMBER-RELEASE-TRUST-8 — `fetch-parts` skips unpacked parts on a `.done` marker without re-verifying contents

- Severity: Low
- Confidence: confirmed-by-code; impact needs-runtime
- Evidence: `is_present` trusts `<cache>/parts/<serial>/<name>.done` containing the manifest
  hash (`tools/recupdate/src/parts.rs:85-91`); present parts are skipped wholesale
  (`:204-218`) — the recipe cache contents are never re-listed or re-hashed. (First unpack is
  sound: streaming hash verified before merge into the cache, `:372-376`, `:414-433`.)
- Impact: deletion/corruption/tampering of the unpacked package cache after first unpack
  persists silently for that serial; the installer proceeds believing the default set is
  present. Mitigations: precondition is write access to the installer target scratch (wiped
  after install, `tools/recstrap/src/bin/recsetup/plan.rs:317-330`); whether Recipe re-hashes
  cache files against its pins at install time was outside this audit. The published gate's
  cold-fetch cells prove the network path, not the skip path under tampering.
- Recommended fix: record the merged file list with hashes at merge time and verify on skip
  (or at minimum verify every expected file still exists with recorded size).

## EMBER-RELEASE-TRUST-9 — Manual ISO verification is self-referential (unsigned checksum, in-band key)

- Severity: Info
- Confidence: confirmed-by-artifact
- Evidence: `emberos-x86_64.sha512` is an unsigned sidecar (its value does match the ISO:
  `a6232057…0dd16`, computed independently). The website instructs "verify its SHA-512
  checksum below" (`docs/website/src/releases/emberos-1.2.json`, `install[0]`); the only
  public copies of the `2026-11` public key are the git-committed
  `distro/keys/release/2026-11.pub` and the `keys` field inside the release's own
  `release.json` — the same distribution channel as the ISO and checksum.
- Impact: a user verifying a downloaded ISO independently has no out-of-band fingerprint;
  compromising the website/GitHub release replaces ISO+checksum+key coherently. Standard
  residual risk, but the install instructions present the checksum as verification.
- Recommended fix: publish the release-key fingerprint through a second channel (release
  notes body already carries the SHA-512 — add the fingerprint there and on the security
  page) and say plainly what the checksum does/does not prove.

## EMBER-RELEASE-TRUST-10 — Freshness/signature parsing loose ends

- Severity: Info
- Confidence: confirmed-by-code
- Evidence:
  - `channel.name` is never validated: `ChannelInfo` has no `name` field
    (`trust.rs:512-519`); any signed manifest (incl. a `release.json` copy) served at the
    stable URL is freshness-judged by its `channel` object whatever its name.
  - `parse_rfc3339` (`util.rs:39-61`) accepts impossible days (Feb 30 rolls into March via
    `days_from_civil`), leap second 60, and bare dates; offset forms (`+00:00`) are rejected
    → "dates cannot be read" stale. Only affects the warn-only freshness decision.
  - Local manifest/signature/list files are read unbounded (`release.rs:526-528`,
    `trust.rs:321-331`) vs the 64KiB network cap (`release.rs:11`) — memory DoS surface for
    root `apply`/`fetch` needs prior write to cache/state dirs.
  - `.sig` parsing skips malformed lines when ≥1 valid line exists (`trust.rs:136-154`) —
    intended multi-signer behavior, noted for completeness.
- Recommended fix: validate `channel.name == "stable"` when present; bound local reads to
  the same 64KiB; range-check day-of-month in the date parser.

---

## Verified correct

- **Signatures genuine.** `release.json` and `stable.json` (64-byte Ed25519, one line, 89-byte
  `.sig` files) verify independently against the public key extracted from shipped
  `base.tar.zst` (`usr/share/levitate/release-keys/2026-11.pub`), not merely the key embedded
  in the manifest. Serial 1 and 2 manifests/caches likewise verify, and all three bases ship
  the identical public key — the 1.0/1.1 → 1.2 signed update path is cryptographically sound
  (publisher side: keys are read from the built `base.tar.zst`,
  `publish.rs:192-201`, verified against current trust + withdrawn,
  `publish.rs:331-345`, and against serial-1/current extracted base keys,
  `xtask/src/tasks/trust_path.rs:103-116`, anchored in committed keys via
  `testing/install-tests/src/release_cache.rs:201-208`).
- **Channel == release.** `stable.json` differs from `release.json` only by the `channel`
  object (JSON diff). The published `channels/emberos/stable.json`+`.sig` on `main` are
  byte-identical to the local signed copies (sha256 `4bd611e1…`).
- **GitHub assets match manifest.** All 8 assets of release `emberos-3` (base, boot, iso,
  parts-server, recipes, SOURCES.txt, release.json/.sig) match manifest sha256+size exactly
  (`gh api` digests); locally, every archive's sha256+size matches the manifest, ISO sha512
  matches sidecar and release body. `release.json`/`stable.json` in the local folder match
  the releases-cache copies. (Note: `stable.json` is not a release asset — channel lives
  only on `main`, as designed.)
- **Downgrade refused on the channel path.** Serial < installed rejected
  (`release.rs:293-300`); publish enforces serial == channel+1
  (`publish.rs:267-272`); `fetch` equal-serial rules (`fetch.rs:63-73`); medium release for
  parts must equal the medium's serial (`release.rs:467-472`).
- **Download integrity.** https-only archive URLs unless the channel itself is an http test
  override (`fetch.rs:238-242`); exact-size + whole-file SHA-256 incl. resumed prefix
  (`net.rs:197-234`, `fetch.rs:249-258`); ureq defaults, no TLS-weakening config
  (`net.rs:10-24`). Parts: hash verified before merge into the recipe cache; tar path/link
  traversal protections spot-checked sound (`parts.rs:372-433,488-557,598-660`).
- **Revocation machinery (when a root exists) is correctly built** — root-only signing,
  kind/schema checks, serial monotonicity vs remembered, 404 fail-closed for Required,
  floor+remembered+published union, root-key entries ignored (`trust.rs:292-319,382-446,
  448-480`). It is currently dead code in production solely because no root key has ever
  shipped (finding 1). Builder ships only git-tracked `*.pub`
  (`tools.rs:1448-1503`); no private key material is tracked in `tools/release-key`
  (`git ls-files`: Cargo/src/README only); the signer refuses a plain key without an
  explicit `--allow-plain-key` (`signer.rs:85-109`) — serial 3's plain-key signing was an
  operator-flagged, disclosed act, not a silent path.
- **Audited source == shipped source.** `tools/recupdate` gitlink at build commit `c0f734b9`
  and at checkout HEAD are both `490262720c1a…`; `release.json`'s recorded submodule pin agrees.
- **Manifest `keys` field is advisory only** — recupdate's `Manifest` has no `keys` field
  (`release.rs:134-160`) and trusts only the shipped key folder, so a lying manifest cannot
  substitute keys. `verification.hardware.records:"missing"` in the signed manifest honestly
  records the VM-only gate waiver.
