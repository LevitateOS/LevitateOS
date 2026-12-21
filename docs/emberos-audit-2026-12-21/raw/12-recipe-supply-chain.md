# EmberOS 1.2 serial 3 — Auditor 12: Recipe supply chain & installation security

- Date: 2026-12-21
- Target: `/home/vince/Projects/lev-wt/final` @ `4daac15f` (release built from `c0f734b9`, recipes submodule `6da8435`), release folder `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI`
- Scope: recipe catalog/index, Ember default server set (`network firewall manuals filesystems web-console backup` + `desktop-libs`), source pins/hashes, LevitateOS mirror, Ginux/host sandbox, recipe execution as root/user, builder package-effects/prebuilts, `/etc` effects, group recipes, `recipe update`/`apply-release` verification, malicious recipe/mirror, backup/firewall/web-console recipes, tests.
- Method: read-only code/artifact inspection + local `python3`/`tar`/`rg` checks. No builds, installs, or VM runs.

## Findings

### EMBER-RECIPE-1 — Unsigned recipe index is the sole trust root for catalog installs/updates
- Severity: **High** · Confidence: confirmed-by-code
- Evidence:
  - `docs/recipe-sources.md:359-362` — "The index is not signed in the first version"; `:309-310` — "Whoever controls the address controls the index."
  - `tools/recipe/src/sources.rs:459-473` `fetch_index()` downloads `index.json` and parses it with `catalog::published()`; no signature check exists anywhere in the path.
  - `tools/recipe/src/sources.rs:711-723` `refresh()` replaces the kept index after only checking `published.source.name == source.name`.
  - `tools/recipe/src/sources.rs:969-970,930-956` — install/update (`Purpose::Install`) fetches a **fresh** index first; `fetch()` (`:1134,1147`) then only verifies downloaded recipe files against that index's SHA-256/size.
  - Official source is a mutable branch over HTTPS: `tools/recipe/src/bin/recipe/runtime.rs:19` — `https://raw.githubusercontent.com/LevitateOS/recipes/{rev}/{path}`, `branch = "master"`.
  - `catalog::published()` (`tools/recipe/src/catalog.rs:506-560`) validates names/hashes/commit shape but cannot authenticate the keeper.
- Impact / attack path: compromise of `LevitateOS/recipes` (or any added source) → next `recipe install/update NAME` fetches attacker index + recipe + pins. Host/Ginux confinement limits build-time theft, but the **payload is then installed and later run unconfined** as the user/agent (catalog includes `claude-code`, `codex`, `opencode`, `muse` — prime credential holders). For `--system` installs on a root *without* release recipes (see Verified), the payload lands in the target root (units, `/etc`, accounts) as root.
  - Mitigations that bound (not close) this: on an EmberOS 1.2 release-carrying root, system groups resolve to `system:` release copies and remote system groups are refused (`sources.rs` `release_refusal`, `commands.rs` `release_instead`); fresh installs use signed release parts, not the catalog. User packages and non-release system installs remain fully exposed. `recipe source add` also prints the keeper/title **from the index itself, after** adding (`commands.rs:2894-2902`), with no confirmation.
- Fix: sign `index.json` (Ed25519/minisign as already designed in `recipe-sources.md:361-362`), pin the official source's public key in the shipped `levitate.toml`, verify on `refresh`/`fetch_index`, and refuse unsigned official-source indexes. Show keeper/address *before* writing a new source.

### EMBER-RECIPE-2 — Ginux-run programs get port-only network: any IP on a granted port, no byte cap
- Severity: **High** · Confidence: confirmed-by-code
- Evidence:
  - `tools/recipe/src/helpers/acquire/net.rs:6-9` — "A Ginux run's domain admits outbound TCP to any address on a granted port … programs a recipe starts are held only to the ports."
  - `tools/recipe/src/inputs/config.rs:18-21` — per-address endpoints and byte caps are explicitly "Not rendered" into the Ginux config; only ports are (`:151,161`).
  - `tools/recipe/src/catalog.rs:129-140` `network_note()` admits this to front ends, but `docs/recipe-ginux-boundary.md:66-69` still claims a hostile build script "cannot … reach an undeclared host" — false for any program-starting recipe.
  - In the shipped catalog, Ginux recipes are `antigravity`, `desktop-runtime`, `go`, `gxx` (`recipes/index.json` `runs_in`), plus any third-party `exec/shell/git/dnf/apk` recipe.
- Impact / attack path: a malicious/compromised Ginux recipe (or a compromised build tool it runs, e.g. `make/cargo/git`) exfiltrates staging-area secrets or fetched-source material to `attacker.example:443` simply because the recipe declares some `:443` endpoint. `NEEDS.network` host grants and `network_max_bytes` do not bind foreign programs. Recipe's *own* HTTP client is correctly pinned (`net.rs` GrantResolver) — the hole is precisely the untrusted-code case Ginux exists for.
- Fix: render numeric endpoint grants (pinned IPs) into the Ginux `[network]`/`[contract.network]` mediator, or run Ginux instances in a netns with nft/ipset pinning + byte accounting; until then, correct `recipe-ginux-boundary.md` and treat `NEEDS.network` hosts as advisory for Ginux recipes in `recipe info` output for *all* front ends.

### EMBER-RECIPE-3 — RPM/APK signatures are never verified at install; SHA-256 pin is the only authenticity check
- Severity: **Medium** · Confidence: confirmed-by-code
- Evidence:
  - `tools/recipe/src/helpers/rpm_package.rs:1-5` — "package authenticity is the recipe's pinned SHA256 contract, so signatures are skipped."
  - `tools/recipe/src/helpers/target.rs:102,374-447` — APK `.SIGN.*`/control segments are skipped as metadata; no signature verification.
  - Builder preseed likewise trusts locks only: `distro/builder/os-recipes/locked-preseed.rhai` `obtain()/fetch()` copy-or-download + `verify_sha256` vs lock row.
  - Contrast (builder lock-time only): `xtask/src/tasks/base.rs:1156` `check_signatures()` with `keys/RPM-GPG-KEY-Rocky-10` (`distro/variants/ember/distro.toml:93`); ember lock header states RPMs "were checked against … the release signing key" at lock time.
- Impact: mirror compromise alone does **not** break installs (content-addressed; wrong bytes are discarded — Verified). But there is no second, independent authenticity signal: whoever can change a pin (EMBER-RECIPE-1) re-pins attacker packages undetectably, and a lock/pins-file edit in the builder repo silently substitutes Rocky/Fedora/Alpine payloads despite `signing_key` declarations. Defense-in-depth that every other distro (dnf/apk GPG) provides is absent on-target.
- Fix: verify RPM (OpenPGP) / APK (signature segment) against the distro keys already shipped/pinned (`RPM-GPG-KEY-Rocky-10`, Fedora/Alpine keys) during `target_extract_*`, at least for `PACKAGES` group recipes and base preseed; fail closed on missing/invalid signatures.

### EMBER-RECIPE-4 — `recipe --system apply-release` performs no signature verification (trusts caller)
- Severity: **Medium** · Confidence: confirmed-by-code
- Evidence:
  - `tools/recipe/src/bin/recipe/cli.rs:425` — "the signature is checked by the caller, the archives' SHA-256 here."
  - `tools/recipe/src/release.rs:190-223` `verify_before_unpack()` and `:227-…` `verify()` only check sizes + SHA-256 **against the folder's own `release.json`** — a self-consistent forged folder (attacker manifest + attacker archives) passes Recipe's checks.
  - Normal callers do verify first: `tools/recupdate/src/release.rs:418` `load_medium_release()` / `:520` `load_fetched()` → `trust.verify()` (`trust.rs:245`, Ed25519), and `recab update` goes through `recupdate fetch` (`tools/recab/src/update.rs:15-21,800`). But Recipe is the privileged writer of base + group recipes + effects into the root; nothing in it re-checks.
- Impact: any script/caller/agent that invokes `recipe --system apply-release <folder>` directly (as root, e.g. `recipe --system --root /mnt apply-release ./folder` in the CLI's own example) installs an unsigned base/recipes tree. TOCTOU also exists between recupdate's verification and Recipe's unpack, mitigated only by root-owned `/var/cache/recupdate` (0755/0644) permissions.
- Fix: verify `release.json.sig` inside `apply-release` against `/usr/share/levitate/release-keys` (same `trust.rs` logic, shared code), refusing unsigned/mismatched folders regardless of caller.

### EMBER-RECIPE-5 — Builder prebuilt downloads are verified only against their own manifest; "signed = exact" is unenforced
- Severity: **Medium** · Confidence: confirmed-by-code (mechanism); needs-runtime (whether serial 3 used downloads)
- Evidence:
  - `distro/builder/os-recipes/prebuilt-fetch.rhai:31-37` — downloads `prebuilt.json` from the GitHub release, checks only `manifest.key == KEY`, then `download_exact()` the archive at `manifest.archive.sha256` **from that same manifest**. Builder re-verification (`distro/builder/src/prebuilt.rs:672-676` `verify_entry`) again compares files to the same downloaded manifest.
  - `prebuilt.rs:19-21` claims "Exact builds (`release build --exact`, or any signed build) never use this" — but `exact_identity()` is set only by the opt-in `--exact` flag (`distro/builder/src/bin/distro-builder.rs:106-112`; `xtask/src/cli.rs:451-458` default `false`); no code ties signing to exactness. `Origin::Downloaded` (`prebuilt.rs:763`) is recorded nowhere that signing later checks.
- Impact: compromise of `LevitateOS/prebuilt` (or the builder machine's local cache, same self-consistency) → arbitrary binaries (install tools, TUI, coreutils, desktop trees) land in non-exact image builds, then are signed as gospel by the release signer. Mitigation exists (`--exact`/`--no-prebuilt` compile everything) but is neither default nor gate-enforced in code found; the shipped artifact's timeline does not record which origin was used, so serial 3 exposure cannot be confirmed or excluded from the artifact alone.
- Fix: sign `prebuilt.json`/archives (same release key), or pin expected archive SHA-256s in the repo; make signed/gate release builds require `--exact` (fail if `Origin::Downloaded|Local` was used) and record origins in the release manifest.

### EMBER-RECIPE-6 — No approval/digest or NEEDS-expansion gate by default in the CLI; `--approve` is opt-in and refused for `--system`
- Severity: **Medium** · Confidence: confirmed-by-code
- Evidence:
  - `tools/recipe/src/approval.rs:26-42` — `Approved::new(None)` when no `--approve` given means "every recipe may run"; approval is purely caller-opt-in.
  - `tools/recipe/src/bin/recipe/system_route.rs:2396-2397` — `--approve` with `--system` is **refused outright**, so system installs/updates can never use digest approval.
  - NEEDS-expansion reporting exists only in the read-only `updates` command (`tools/recipe/src/updates.rs:44-…` `changes()`, used at `commands.rs:2315`); `update_from` does not gate on `added/raised` network/inputs/outputs.
  - Partial mitigation: recmcp passes `--approve` for user installs after a human grant (`tools/recmcp/src/ops/recipe.rs:712-721`) and asks a question for single-root system installs (`tools/recmcp/src/tools/system.rs:32-45`) — but system questions carry names, not digests/NEEDS deltas, and the direct CLI/GUI-less paths (the documented admin/agent workflow) have no gate at all.
- Impact: a catalog update that silently widens `NEEDS.network`, adds a `system` output, or swaps payloads is installed by `recipe update NAME` / `recipe --system install NAME` with no prompt — precisely the path an LLM agent (the product premise) will take unattended.
- Fix: require `--approve` (digest) for remote-source installs/updates by default in interactive/agent contexts; add a system-route equivalent (approve the *plan*: packages + recipe digests + NEEDS changes + effects) instead of refusing approval; refuse-or-warn on NEEDS expansion at update time.

### EMBER-RECIPE-7 — Release limits falsely claim Landlock confines Recipe programs
- Severity: **Low** · Confidence: confirmed-by-artifact + confirmed-by-code
- Evidence:
  - `docs/website/src/releases/limits.json:497` (`no-mac`, listed in EmberOS 1.2 limits): "Landlock confines Recipe's sandboxed programs."
  - No Landlock usage exists in `tools/recipe/src` or `tools/ginux` (only `CONFIG_SECURITY_LANDLOCK=y` in `distro/variants/_shared/kconfig:609` and Ginux's syscall *denylist* entries `landlock_create_ruleset/add_rule/restrict_self` in `tools/ginux/crates/ginux-fs-policy/src/lib.rs:1660-1678`).
  - `docs/recipe-ginux-boundary.md:400` says the opposite: "Landlock as a second wall is not added."
  - Actual confinement is: host seccomp (`worker/run.rs:392` `forbid_programs`), `openat2(RESOLVE_BENEATH|…)` (`helpers/confine.rs:32`), drop-to-run-uid (`host/identity.rs:45`), and Ginux ptrace mediation.
- Impact: published trust statement overstates the sandbox; users/auditors relying on Landlock (e.g. assuming socket/path mediation is kernel-enforced for Ginux programs) are misled. The `no-mac` disclosure itself is otherwise accurate.
- Fix: correct the `no-mac` text to name the real mechanisms (seccomp + openat2 + unprivileged uid on host; Ginux supervision in-domain), or implement Landlock and then claim it.

### EMBER-RECIPE-8 — Sysusers creation permits explicit uid/gid 0 for new names and duplicate ids
- Severity: **Low** · Confidence: confirmed-by-code
- Evidence: `tools/recipe/src/accounts.rs:155,226-260` `create_avoiding()` — existing names are skipped, but a new name with an explicit id is inserted with no check that `uid==0 ⇒ name=="root"`, no duplicate-uid refusal, and `m user group` membership lines (`:292-…`) can add the new account to privileged groups. Shadow password is locked (`"!*"`/`u!`), limiting login paths.
- Impact: a system payload shipping `usr/lib/sysusers.d/*.conf` with `u evil 0:0 … /bin/bash` or `m evil wheel` mints a uid-0 alias / wheel member without running any scriptlet — undermining the "package scripts never run" model for distro packages in builder package-effects. Bounded because a malicious *system recipe* is already root-equivalent in the target (it can ship enabled units), so this is defense-in-depth for the RPM-payload threat model, not a standalone escalation.
- Fix: refuse explicit `0` ids for non-root names, refuse ids already bound to another name, and require explicit acknowledgment for `m` lines naming privileged groups from package sysusers.

### EMBER-RECIPE-9 — Effects-recipe read-only mount view silently falls back to the live root
- Severity: **Low** · Confidence: needs-runtime
- Evidence: `tools/recipe/src/host/root_view.rs:15-19,44-62` — where the kernel refuses the mount-namespace view, `inputs/root` becomes a symlink to the real root and "the unprivileged uid alone protects it: … a folder everyone may write (`tmp`) does not." Only a stderr diagnostic is printed.
- Impact: on kernels/containers without mount privilege, the root's own cache tools (run after every system change) execute against the writable target root; a tool bug or malicious root content (e.g. crafted `.gschema.xml`) can write outside the effects output tree into world-writable parts of the root. Mitigations are strong: effects recipe itself is heavily gated (Verified), worker is unprivileged, sockets are seccomp-forbidden.
- Fix: fail closed (refuse system changes) when the view cannot be made, or at minimum surface a hard warning in the change report/history, not only a diagnostic line.

### EMBER-RECIPE-10 — Mirror-fallback install scenario is not gated for EmberOS
- Severity: **Low** · Confidence: confirmed-by-code
- Evidence: `testing/gate.toml:82` — `group-mirror-fallback` runs only `distro = ["levitate", "acorn"]`; the scenario (`testing/install-tests/src/scenarios/group_mirror_fallback.rs`) exercises the `printing` group, which EmberOS does not ship. `xtask mirror check` does cover every pins section including `[emberos …]` (`xtask/src/tasks/mirror.rs:98`), so mirror *presence* is checked, but install-time fallback for Ember's server groups (`network/firewall/filesystems/backup/web-console` on Rocky pins) has no end-to-end gate cell.
- Fix: add an Ember variant of the scenario (e.g. `manuals`/`backup` with 404-upstream pins) to the gate.

## Verified correct

- **Shipped default set integrity (artifact):** `recipes.tar.zst` in the serial-3 release folder contains exactly the 12 expected files (6 server groups + `desktop-libs`, `.rhai`+`.pins`); every file is byte-identical to `recipes/` in the checkout (SHA-256 compared for all 12, all match). Release manifest `recipes.revision = 6da8435…` matches the recipes submodule pin; `release.json.sig` present.
- **Catalog index consistency:** all 88 entries in `recipes/index.json` match on-disk file SHA-256/size (0 mismatches, checked locally). `lockscreen`/`look`/`os-facts` are absent from the index because they are modules (no `RECIPE_API`/`NEEDS` package), not missing recipes.
- **Pin hygiene in catalog:** every `SOURCES` URL is HTTPS with a SHA-256; no plain-`http://` URLs in `recipes/*.rhai|*.pins`; the only `http_get`/`fetch_bounded` uses are inside `go.rhai:48-49` and `python.rhai:47-51` `latest()` (invoked only by `updates --upstream`, through the worker backend). All default-set pin hosts are within declared `NEEDS.network` (checked per recipe, including `desktop-libs`).
- **Mirror & offline cache add no trust (correctly):** mirror objects are content-addressed by SHA-256 and verified before use, wrong bytes discarded (`tools/recipe/src/mirrors.rs:32`, `helpers/acquire/download.rs` `from_mirrors`/`from_cache:236` with tee-hash + `O_NOFOLLOW` open). `RECIPE_MIRRORS` parsing enforces HTTPS/loopback, ≤2 mirrors, no credentials. Mirror compromise = availability loss only. Covered by `tools/recipe/tests/e2e/mirror.rs` and the (Levitate/Acorn) `group-mirror-fallback` scenario.
- **Host-run confinement is real:** static eligibility analysis + program helpers unregistered in host workers (`execution.rs`, `helpers/mod.rs:69-106`), seccomp forbidding `execve/fork/clone-nonthread` (`worker/run.rs:392`), `openat2 RESOLVE_BENEATH` descriptor walks (`helpers/confine.rs:32`), root runs drop to a per-run uid from `0x70000000` with caps/securebits locked and process sweep (`host/identity.rs:45`), closed worker environment (`env_clear` + allowlist in `host.rs`/`inputs/env.rs`), and resolver-pinned network with byte caps for Recipe's own client (`helpers/acquire/net.rs`).
- **Effects recipe gate:** `check_effects_recipe` (`tools/recipe/src/system.rs:2536-2567`) requires root, the recipe to be the target root's own `/usr/lib/recipe/effects.rhai` (dev+ino match), root-owned and not group/world-writable, single-file (no extends/imports/pins). Effects programs additionally run socketless (seccomp `forbid_sockets`).
- **System-group protection on release roots:** `system:` release recipes take precedence over remote sources for system changes, and remote *system groups* are refused on a root carrying a release (`sources.rs` `release_refusal`/`Release::carries`, `commands.rs` `release_instead`); needed recipes resolve within the release (`sources.rs:958-964`). Fresh-install default set comes from signed parts: `recupdate fetch-parts` verifies the Ed25519-signed medium manifest (`tools/recupdate/src/release.rs:418`, `trust.rs:245`) and each part's SHA-256 (`parts.rs` `fetch_and_unpack_part`).
- **Update path signing (recupdate):** channel/fetch/resume all re-verify signatures (`release.rs:520` `load_fetched`, `fetch.rs` `get_archive` hash-vs-signed-manifest); `Recipe`'s own `verify()` is the weak link (EMBER-RECIPE-4), not recupdate.
- **User-package surface:** setuid/setgid refused and modes normalized to 0555/0444 on activation (`tools/recipe/src/packages.rs:909,945,1007-1010`); package trees restricted to `bin/`/`share/`/`lib/` with checked links.
- **TLS:** `ureq` with `native-certs`, no insecure/danger flags found in recipe/recupdate sources; source fetching is HTTPS-only except loopback (`sources.rs` `check_address`).
- **Firewall default:** `recipes/firewall.rhai:65` writes a public zone allowing only `ssh`, `dhcpv6-client`, `mdns` — TCP 9090 (web console) correctly closed by default in 1.2, matching `emberos-1.2.json`. (The stale `web-console-unverified` text in `limits.json` is marked `fixed_in: emberos 1.2` and is not in the 1.2 limits list.)
- **Builder lock-time verification:** Ember base/desktop group pins derive from locks whose RPMs were GPG-checked at lock time (`xtask/src/tasks/base.rs:1156` `check_signatures`, Rocky key pinned in `distro.toml:93`); builder preseed verifies SHA-256 against those locks and the mirror holds every pinned file by hash (`cargo xtask mirror check` covers all sections).

## Scope notes / non-findings

- `backup` (restic from Fedora RPM via native extraction, SHA-256 pinned), `web-console` (prebuilt tarball SHA-256 pinned in-recipe, manual key rotation documented in-file), `network`/`manuals`/`filesystems` group `configure()` writes (service links, `etc/firewalld` zone) are all consistent with their declared NEEDS and the release-source protection above; no unpinned or plaintext fetch was found in any of them.
- The known disclosed limits (`no-revocation`, `no-mac` kernel aspect, clear-text signing key, `network-for-desktop`, `daily-check`) were not re-reported; EMBER-RECIPE-7 concerns only the incorrect Landlock sentence inside the `no-mac` disclosure.
