# 1. AcornOS container product (local OCI tar)

## Source
Not applicable (human request 2026-12-13: container AcornOS for Docker/Podman/Railway, no A/B).

## Goal
`cargo xtask build container acorn` prepares the AcornOS base tree and packs a reproducible local OCI layout tar with no A/B and no recab.

## Approved scope
- `distro-contract`: new `ProductId::Container` (Base flavour, prepared-not-ISO, no scenarios).
- `distro-builder`: container `ProductBuild`, prepare path reusing the system part, container filter (drop kernel/modules/firmware/boot/recab/A-B/live/test bits), OCI layout writer (one layer + config + manifest, digest identity).
- `xtask`: `build container <distro>` wiring (AcornOS-only refusal for others), reusing `distro-builder` commands.
- Refuse `container` in ISO-only paths (`release build`, `iso_products`, scenario inputs).

## Non-goals
- No `release.json` change, no publish, no GHCR push (gate 2).
- No LevitateOS container, no desktop in container, no Distrobox image.
- No ISO/boot/kernel builds, no VM scenarios.

## Completed work
- [x] Gate alignment approved (two gates, no-recab-at-all, GHCR + releases asset).
- [x] Contract change (`distro-contract` `ProductId::Container`: Base flavour, prepared-not-ISO, no scenarios).
- [x] Builder filter + OCI pack (`distro-builder` `container.rs`, `product.rs`, `pipeline/products.rs`, `cli.rs` `container pack`, `distro-builder.rs` dispatch, `artifacts.rs` `pack_container_cmd` + AcornOS-only refusal).
- [x] xtask wiring (`build container <distro>`, AcornOS-only refusal).
- [x] `cargo check` evidence (see Evidence).
- [ ] Human checkpoint review.

## Remaining work
- [ ] Human checkpoint review (no gate 2 work until accepted; nothing committed — see Decisions).

## Acceptance criteria
- `ProductId::Container` exists, `name()` is `container`, `flavour()` is Base, `is_iso()` is false, not in `iso_products()`, no scenario takes it.
- `container` prepare reuses the system part tree (same base the ISO installs), overlay empty.
- Filtered tree has no `usr/bin/recab`, no `usr/lib/recab`, no trial unit, no `usr/lib/modules`, no firmware dirs, no UKI/loader bits.
- OCI output has `oci-layout`, `index.json`, `blobs/sha256/*` with one layer + config, `Cmd ["/bin/sh"]`, `amd64`/`linux`, LevitateOS annotations.
- `cargo xtask build container levitate` refuses (AcornOS-only); `acorn` proceeds to prepare/pack path.

## Verification plan
- `cargo check -p distro-contract -p distro-builder -p xtask` -> success.
- `cargo test -p distro-contract` (if seconds-cheap) -> success.
- `distro-builder --help`/`usage` lists `container` in products but not in release/ISO products -> observed output.
- No image build, no VM, no registry push (standing rule: long builds only on explicit permission).

## Evidence
- Human approvals (2026-12-13): two gates, no-recab-at-all, GHCR + releases asset.
- `cargo check -p distro-contract -p distro-builder --offline` -> success (one move error in `container.rs` fixed, re-check green).
- `cargo check -p levitate-xtask --offline` -> success (covers `xtask` Container wiring; `install-tests` compiled too).
- `cargo build --offline -p distro-builder --bin distro-builder` -> success (20.9s); usage renders `container pack` line and `container` in `product prepare` products.
- `distro-builder --repo-root . release build container acorn` -> refused as designed: `'container' is prepared, not built into a release ISO; release products: test-base-rootfs | test-live-ssh | test-install-base | release | test-release`.
- Honest failure: a CLI probe (`product prepare container acorn /tmp/nope`, piped to `head`) briefly started real part-building before SIGPIPE killed it; verified afterwards: no `distro-builder` process alive, no `/tmp/nope`, no new `.tmp-*` part dirs. Only ignored-dir writes (cargo target). Lesson: parse checks must use `badcmd`-style refusals, never a valid prepare/pack command.
- Unverified by design: no container image built, no podman/docker import, no registry push (standing rule: long builds only on explicit permission). Gate 2 covers those after an explicit build go.

## Decisions and limitations
- No recab at all (not present-inert); single root, no A/B marker.
- No branches per `AGENTS.md` (overrides HDAE branch question); work on `master`/`main`, submodule first then superproject pointer.
- Unbuilt: no container image built in this gate beyond typecheck + CLI usage/refusal probes.
- Not committed: the checkout holds the user's unrelated uncommitted work (`distro/contract` capabilities/lib/schema/validate, `distro/builder` os-recipes/desktop/readme, `xtask` base/gate/groups/release/setup tasks, etc.), so committing my files would sweep it up. Commits wait for the owner's call: `distro-contract` + `distro-builder` first, then the superproject pointer + `xtask` + `hdae/` in one pathspec.

## Delivery strategy
- Working branch: `master` (superproject); submodules on their `.gitmodules` branch (`distro-contract: master`, `distro-builder: main`)
- Intended base: not applicable (no PRs)
- Pull request: not intended
- Planned commits:
  1. `distro-contract` Container product
  2. `distro-builder` container filter + OCI pack + CLI
  3. `xtask` build container wiring + superproject pointers
  4. `hdae` ledger for gate 1 (this project)
- Actual commits: pending

## Review policy and outcome
Checkpoint: stop after `cargo check` evidence, request human review. Gate stays in `gates-todo/` until accepted. No gate 2 work before acceptance.
Outcome (2026-12-13): human accepted gate 1 as-is and authorized the full loop (prebuilt kernel, system rebuild, container pack, podman smoke test). Gate 2 activated for the build+test half; manifest/publish/GHCR wiring follows separately.
