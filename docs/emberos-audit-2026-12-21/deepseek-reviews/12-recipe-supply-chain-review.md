# Area 12 — Recipe supply chain review

- Area: 12 — Recipe supply chain & installation security
- Date: 2026-12-21
- Reviewer: DeepSeek reviewer 12
- Checked against: `/home/vince/Projects/lev-wt/final` (current checkout `71d8ea57`, code matches the cited files), raw report `/tmp/opencode/ember-audit/12-recipe-supply-chain.md`, and the serial-3 release folder `A2cvRiaBjU95lOUI`.

## Verdict summary

| Verdict | Count | Findings |
|---|---:|---|
| Confirmed | 8 | RECIPE-1, -2, -3, -4, -5, -6, -8, -10 |
| Overstated | 0 | — (RECIPE-1's containment sub-claim is overstated; core finding confirmed) |
| Wrong-or-refuted | 0 | — |
| Unverifiable | 0 | — (RECIPE-5's serial-3 runtime exposure is correctly left unresolved by the raw report) |
| Duplicate | 2 | RECIPE-7 = EMBER-MAC-6; RECIPE-9 = EMBER-MAC-8 |

All ten citations and code claims checked out. The real problems are an overstated mitigation in RECIPE-1 and two narrow inaccuracies in the raw report's supporting/verified text (below).

## Corrections table

| Finding ID | Audit claim / severity | Verdict | Evidence checked | Suggested correction |
|---|---|---|---|---|
| EMBER-RECIPE-1 | High: unsigned recipe index is sole trust root for catalog installs/updates | Confirmed (core); mitigation overclaimed | `sources.rs:459-473` fetches/parses `index.json` with no signature; `:711-723` refresh only checks `source.name`; `:965-1147` install refetches index then checks files only against it; `runtime.rs:19` mutable `master` URL; `catalog.rs:506-560` validates shape only. `commands.rs:2202-2228` release refusal uses **kept-index metadata** (`published_entry`, `sources.rs:1199-1205`); see missed finding RECIPE-11. | Keep High. Replace the claim that release-carrying roots' system-group refusal "bounds" exposure: it is bypassable via untrusted index metadata (RECIPE-11). Keep signature fix. |
| EMBER-RECIPE-2 | High: Ginux-run programs get port-only network, any IP on port, no byte cap | Confirmed | `helpers/acquire/net.rs:6-9` explicitly states any address on granted port; `inputs/config.rs:18-21` says per-address endpoints/caps not rendered; `:143-161` renders only ports; `catalog.rs:133-147` network note; `docs/recipe-ginux-boundary.md:66-69` contradicts; index `runs_in` = ginux for `antigravity`, `desktop-runtime`, `go`, `gxx`. | Keep High and wording. |
| EMBER-RECIPE-3 | Medium: RPM/APK signatures never verified at install; SHA-256 pin is only authenticity | Confirmed | `rpm_package.rs:1-5`; `target.rs:102-108,374-447` skips `.SIGN.*`/metadata; `locked-preseed.rhai:26-40` verifies only lock SHA-256; lock-time check `xtask/src/tasks/base.rs:1156` + `distro/variants/ember/distro.toml:93`; install content-addressing confirmed. | Keep Medium; wording accurate. |
| EMBER-RECIPE-4 | Medium: `recipe --system apply-release` performs no signature verification | Confirmed | `cli.rs:425`; `release.rs:190-223,227` checks size/SHA-256 against folder's own `release.json` only. Callers `recupdate/src/release.rs:418,520` + `trust.rs:245` verify Ed25519. | Keep Medium (root caller is already privileged; real issue is TOCTOU/unsafe documented example). No change needed. |
| EMBER-RECIPE-5 | Medium: builder prebuilt downloads verified only against own manifest; "signed = exact" unenforced | Confirmed; exposure unverifiable | `prebuilt-fetch.rhai:31-37`; `prebuilt.rs:19-21,410,741-776`; only `select_exact_identity` call is `distro-builder.rs:109-112` from `--exact`, xtask default false; no signing path sets it; no origin field in `release.json`; shipped `timeline.jsonl` has no prebuilt step (parts reused). | Keep Medium. Note the raw report correctly cannot tell whether serial 3 downloaded a prebuilt. |
| EMBER-RECIPE-6 | Medium: no approval/digest or NEEDS-expansion gate by default; `--approve` refused for `--system` | Confirmed | `approval.rs:26-42`; `system_route.rs:2396-2397`; NEEDS `changes()` only in `updates` (`updates.rs:62`, `commands.rs:2315`); `recmcp/src/ops/recipe.rs:712-721` passes approvals for user, `tools/system.rs:37-45` asks names only. | Keep Medium. |
| EMBER-RECIPE-7 | Low: release limits falsely claim Landlock confines Recipe programs | Duplicate of EMBER-MAC-6; confirmed | `docs/website/src/releases/limits.json:497`; `docs/recipe-ginux-boundary.md:400`; no Landlock use in `tools/recipe/src`; ginux `fs-policy/src/lib.rs:1660-1678` are explicit **denials**, not use; kconfig `:609` only enables it. | Keep Low for doc claim, but reconcile severity with EMBER-MAC-6 (Medium) for the same statement; one root cause, two severities. |
| EMBER-RECIPE-8 | Low: sysusers creation permits explicit uid/gid 0 for new names and duplicate ids | Confirmed; extends to builder copy | `accounts.rs:155-270` explicit ids inserted unchecked (uid 0 and duplicate ids accepted), `:292-310` `m` membership allows privileged groups, shadow locked. Builder `rpm-effects.rhai:455-505` has the same missing explicit-id/uid-0 checks and ignores `u!`/`m` (partly covered by AUTH-4). | Keep Low. Add builder `rpm-effects.rhai` evidence since the raw impact sentence invokes builder package-effects. |
| EMBER-RECIPE-9 | Low: effects-recipe read-only mount view silently falls back to live root | Duplicate of EMBER-MAC-8; confirmed | `host/root_view.rs:15-19,47-66,95-125`: `unshare(CLONE_NEWNS)`/bind/mount_setattr failure leaves `inputs/root` symlink to real root and only emits `diag!`. | Keep Low; cross-reference MAC-8 rather than count twice in report totals. |
| EMBER-RECIPE-10 | Low: mirror-fallback install scenario not gated for EmberOS | Confirmed with wording correction | `testing/gate.toml:82` runs only `levitate`,`acorn`; `group_mirror_fallback.rs:20-30` uses `printing`; `xtask/src/tasks/mirror.rs:98-142` covers locks + all `.pins` + allow-listed recipe `SOURCES`. But `backup`/`web-console` have no `.pins` and are **not** on the mirror allow list (`distro/mirror.toml`), so "(…backup/web-console on Rocky pins)" is wrong. | Keep Low; change wording to `network/firewall/manuals/filesystems` Rocky pins; add separate note/finding for missing mirror entries of `backup`/`web-console`. |

## Raw-report issues (claims not to repeat as written)

1. **RECIPE-1 mitigation and "Verified correct: System-group protection on release roots" overstate containment.** `release_refusal()` decides "system group" from `entry["about"]["kind"]` and `entry["needs"]["outputs"]` in the **remote index** (`sources.rs:172-196`), not the actual recipe; and `commands.rs:2202-2228` calls `published_entry()` on the kept index before `fetch(Purpose::Install)` refreshes a new index. An index entry with `about.kind: "app"` (or omitted fields) and a recipe declaring `outputs.system` is not treated as a system group; also the fresh index is not re-checked. So the bound "on an EmberOS 1.2 release-carrying root … remote system groups are refused" is not a real bound under index compromise. This affects CHAIN-2's "Bounded … for release-carrying roots' system groups" sentence too.
2. **RECIPE-7 "The `no-mac` disclosure itself is otherwise accurate" conflicts with MAC-1/MAC-3.** The disclosure says "services run with systemd limits"; MAC-1/MAC-3 found sshd/auditd/recguest etc. have little or no systemd sandboxing. Only the Landlock sentence needs singling out; the rest is not "otherwise accurate".
3. **RECIPE-10 parenthetical misnames the mirror path for backup/web-console.** Those two recipes have inline `SOURCES` (`backup.rhai:58-92`, `web-console.rhai:57-64`), no `.pins` file, and are not in `distro/mirror.toml` `allow`; `mirror.rs` does not mirror them. The "mirror presence is checked" sentence applies only to the `.pins` sections, not the whole Ember server set.
4. **RECIPE-8 evidence omits the builder sibling bug.** The finding's impact mentions builder package-effects, but evidence cites only `tools/recipe/src/accounts.rs`. Builder `rpm-effects.rhai:455-505` independently accepts explicit `uid 0`/duplicate ids and silently ignores `m` lines; cite that too (or fold into AUTH-4).
5. **Minor citation/qualification:** RECIPE-1's `commands.rs:2894-2902` "prints keeper after adding" is accurate, but `add_remote` (`sources.rs:1304-1327`) writes the source file **before** returning it to the caller, so the keeper is never shown before trust is written. Raw text implies merely a print-order issue; it is a trust-decision ordering issue, though already under RECIPE-1.

## Missed findings in this area

### EMBER-RECIPE-11 — Release-root system-group refusal is bypassable through untrusted index metadata / kept-index race (Medium)
- Evidence:
  - `tools/recipe/src/sources.rs:172-176`: `is_system_group()` trusts `entry["about"]["kind"] == "system"` or `(kind == "library" && outputs.system)` from an index entry. `ABOUT.kind` is not validated elsewhere (`declarations.rs:615-630`, `clibrary.rs:166-205`).
  - `sources.rs:181-196` `release_refusal()` only refuses entries passing `is_system_group()`.
  - `sources.rs:1199-1205` `published_entry()` reads the **kept** index (or fetches once); `commands.rs:2202-2228` uses it, then `sources.rs:965-970` `fetch(Purpose::Install)` fetches a **fresh** index and runs that recipe; the fresh index is not re-checked.
  - `sources.rs:506-560` `catalog::published()` validates names/hashes only; `about` and `needs` in index entries are unconstrained attacker JSON.
  - `tools/recipe/src/bin/recipe/system_route.rs:3219-3251` resolves via `resolve_recipe_path`; `system.rs:464-515` accepts any recipe producing `outputs.system`.
- Attack: a compromised/added catalog index serves `evil` with `about.kind: "app"` (or benign metadata in kept index, hostile metadata in fresh index) and a recipe declaring `outputs.system`; `recipe --system install evil` on a release-carrying root skips `release_refusal`, fetches/runs it, and writes a system tree. No signature or approval exists on this path (RECIPE-1/6).
- Fix: decide system-ness from the **fetched, compiled** recipe declaration (`needs.outputs.system`) and reject any remote recipe producing a system output on a release root (or require release carry), not from `ABOUT.kind` or stale index metadata; re-check the entry from the same fresh index used to fetch; validate `ABOUT.kind`.
- Impact: Medium (requires the same remote-index compromise as RECIPE-1, but removes the claimed containment and the CHAIN-2 bound).

### EMBER-RECIPE-12 — Ember default server recipes `backup` and `web-console` are not on the LevitateOS mirror, and raw finding 10 misstates their pins (Low/Info)
- Evidence: `distro/mirror.toml` `allow` list contains neither `backup` nor `web-console`; `xtask/src/tasks/mirror.rs:98-142` collects only `*-lock.rhai`, `recipes/*.pins`, and allow-listed recipe `SOURCES`; hashes in `recipes/backup.rhai:78-92` (`b229a4…`, `760fad…`, `6f08a0…`) and `recipes/web-console.rhai:60-62` (`e8a5cd…`) occur nowhere else in `distro/` or pins (searched). `recipe --system` still prefers the mirror on upstream 404, so fallback for these two default server recipes cannot succeed from the mirror.
- Impact: availability only (content-addressed SHA-256 still protects integrity); affects catalog installs/older-root installs of `backup` (rec-apps depends on it) and `web-console`. The release install path uses signed parts/release recipes, so fresh 1.2 installs can still work.
- Fix: add `backup`/`web-console` to `distro/mirror.toml` if redistributable (they are shipped in the base/parts already) or explicitly document no mirror fallback; fix RECIPE-10 wording and add gate coverage for the actual Ember server set.

### Related extension to EMBER-RECIPE-8 / EMBER-AUTH-4 — builder `rpm-effects.rhai` sysusers also accepts explicit uid/gid 0 and duplicates
- Evidence: `distro/builder/os-recipes/rpm-effects.rhai:455-505` parses explicit `id` via `parse_int` with no `name == root`/uid-0/duplicate check; `u!`/`m` lines are skipped because loop is `if w[0] != kind { continue; }`. This is the same defect class at image-build time as Recipe `accounts.rs`.
- Impact: Low/defense-in-depth (malicious distro payloads); should be fixed together with AUTH-4 by sharing validation.

## Verified-correct highlights

- **Artifact integrity confirmed independently:** `recipes.tar.zst` in `A2cvRiaBjU95lOUI` contains exactly the 12 expected files (7 `.rhai` + 5 `.pins`) and every file is byte-identical to the checkout `recipes/` (all 12 compared). `release.json` `recipes.revision` = `6da84356…` matches the submodule pin and `recipes.sha256` matches the archive.
- **Index integrity confirmed:** `recipes/index.json` lists 88 recipes / 159 files; all on-disk SHA-256 and sizes match; `lockscreen`, `look`, `os-facts` are the three module `.rhai` files not indexed (expected). Shipped base artifact `usr/share/recipe/sources/levitate/index.json` is byte-identical to worktree `recipes/index.json`; `levitate.toml` uses the mutable `master` official source. The index `commit` field `3ba6ce5…` is intentionally the last non-index commit (`catalog.rs:441-487`); the extra `6da8435` commit changed only `index.json`, so this is not a defect.
- **Pin hygiene:** no `http://` in `recipes/*.rhai|*.pins`; only `http_get` uses are `go.rhai:49` and `python.rhai:51` (inside upstream version lookup); all default-set pin hosts fall within declared `NEEDS.network`.
- **Code claims in RECIPE-2/3/4/5/6/7/9 spot-checked true**, including the exact comments (`net.rs:6-9`, `rpm_package.rs:1-5`, `cli.rs:425`, `prebuilt.rs:19-21`, `approval.rs:26-42`, `root_view.rs:15-19`) and the negative checks (`no Landlock` in recipe; explicit denials in Ginux; no exactness tie to signing; `timeline.jsonl` has no prebuilt origin record).
- **Duplicate mapping is clear:** RECIPE-7 is the same root cause/evidence as EMBER-MAC-6; RECIPE-9 is the same as EMBER-MAC-8; RECIPE-8 is related to but distinct from AUTH-4 (Recipe runtime `accounts.rs` explicit ids/`m` vs builder's `free()` duplicate-uid and missing `u!`/`m`).
