# 2. AcornOCI release (signed asset + GHCR)

## Source
Not applicable (follow-up of gate 1, accepted 2026-12-13).

## Execution (authorized 2026-12-13)
This run covers the build+test half only: prebuilt kernel, system rebuild,
`cargo xtask build container acorn`, podman/docker load + smoke test.
Manifest entry, `release publish` upload, and GHCR push are explicitly later:
they need a release flow and the built digest, and `release publish` refuses
unverified gates. Nothing here publishes anything.

## Goal
The container image ships on the one release track: signed `release.json` entry, asset in `LevitateOS/releases`, same digest pushed to `ghcr.io/levitateos/acornoci`.

## Approved scope
- `release.json`: `container: {url, sha256, size, digest}` beside `base`/`boot`/`iso`, signed with the release key.
- `release publish`: upload OCI tar, verify digest, push GHCR tags (`:<version>`, `:stable`) with the same digest.
- Host verification: `podman`/`docker` import, run `sh`, check `NAME="AcornOCI"` and `ID=acornos`, CA bundle fetch works, `recab` absent, Recipe present.
- Docs/website settled wording: independent, built from Alpine packages; AcornOCI has its own pages, with no A/B language.

## Release condition (human decision 2026-12-14)
The image leaves out Recipe's 1.3 GB compiler image. With the `root-reference` kept, Recipe downloads it on first use from `https://github.com/LevitateOS/prebuilt/releases/download/recipe-runtime-<first 16 hex>/image.oci.tar.zst`. Before AcornOCI is released, the compiler image that the image's `root-reference` names must be published (`cargo xtask prebuilt publish-runtime`, needs the owner's yes) and its URL must answer. Image 39aa16d2ae8ec236 was published on 2026-12-14 (owner approved) and an anonymous download gave back the same bytes; a later pin needs its own publish and check.

## Non-goals
- No container updater, no registry GC policy, no Railway-specific manifest beyond generic OCI.
- No LevitateOS container, no desktop container.
- No ISO rebuilds beyond what the release already makes.

## Completed work
- [x] Gate 1 accepted as-is 2026-12-13; build+test half authorized.
- [x] Kernel step: `cargo xtask build kernel acorn --prebuilt` -> already installed (6.18.63-acorn), instant.
- [x] `cargo xtask build container acorn` attempt 1 (01:57–~03:00): failed in `product prepare` -> system part -> licence check, 508 AcornOS origins' source bundles missing from the sparse local store (943 files / 1.1 GB). Container filter/pack never reached — not a container-code failure. Package downloads themselves worked via the mirror fallback.
- [x] Image built 2026-12-14 and smoke-tested with Podman 6.1.4 (see Evidence).

## Remaining work
- [ ] Host import test with Docker (Podman done 2026-12-14: pull, tag, run, `sh`, HTTPS, `recipe` as `acorn`); Railway not tried.
- [ ] Rebuild with builder `4554fdb` (system programs on PATH, AcornOCI's own addresses in os-release) and with recmcp, once all of it is pushed; needs the owner's yes.
- [ ] Refill `.artifacts/store` from `LevitateOS/mirror` and build from that. Not done: the 2026-12-14 build used a copy of the local store.
- [ ] Manifest + publish + GHCR wiring (explicitly later; needs release flow + built digest).
- [x] Publish the compiler image named by the `root-reference` and check its URL answers (release condition above; done for 39aa16d2ae8ec236, check again when the pin moves).
- [x] Docs wording: website and docs page state the measured facts (2026-12-14).
- [ ] Human checkpoint review.

## Acceptance criteria
- Fresh AcornOS release carries signed `container` entry with matching SHA-256/size/digest.
- `LevitateOS/releases` holds the OCI tar asset; GHCR tags resolve to the same digest.
- Imported image runs `/bin/sh`, `os-release` names AcornOCI, `https` fetch works, `which recab` fails, `recipe --help` works.
- Docs describe AcornOCI as an independent system for Docker/Podman/Railway with no A/B.

## Verification plan
- `cargo check -p distro-builder -p xtask` -> success.
- After explicit build go only: `cargo xtask build container acorn`, `cargo xtask release publish acorn --dry-run`-style checks, `podman load` + `podman run --rm <image> sh -c '...'` -> expected output; record exact commands and outputs.
- No build/publish runs before the owner's explicit go.

## Evidence
- Kernel: `[skip] acorn kernel 6.18.63-acorn is installed`.
- Attempt 1 full log: shell output `sh_26ce76d560011G5Jf31Eu3WKPd.out` (1.6 MB). Proximate error: `4: 508 AcornOS origins yield no licence file ... its bundle .artifacts/store/sha256/<hex> is not in the store` + way-forward text. Full chain: `product prepare container acorn` -> `building the system part` -> `preparing the system tree` -> `preparing the acorn system rootfs`.
- Store census: 943 files, 1.1 GB; Dec 9 `sources.json` says complete for serial 1 (stale). Committed locks + `licence-files.toml` (105 lines) unchanged — with bundles present this passed before, so `LEVITATE_LICENCE_GAPS=allow` deliberately not used.
- Measured 2026-12-14, Podman 6.1.4, Linux x86_64, with root and rootless: image archive 124,876,288 bytes (125 MB), built 2026-12-14, without Recipe's 1.3 GB compiler image. `podman pull oci-archive:acornoci.oci.tar`, tag and run work; a one-off `/bin/sh` works; HTTPS works; a container that keeps running keeps its home folder when replaced (volume on `/var/home/acorn`).
- The image has an ordinary account `acorn` (uid 1000, home `/var/home/acorn`) and starts in `/work` as root. As `acorn` (`podman exec -u acorn`), `recipe install bat`, running `bat` and `recipe remove bat` work, with and without root. As the container's root, `recipe --system install jq` works with root Podman and fails with rootless Podman.
- Recipes that build inside Ginux, such as `go`, do not work in the container: Recipe refuses them. The compiler image is published and its download address answers, but nothing in the container can use it yet.
- Built from superproject `e30f9edf`, builder `aac074d`. Manifest digest `sha256:06e2e1d47165054cce3ff43b11e6c7e3365f0956d876a1d710d6de59a3a27e23`, equal to the hash of the manifest in the archive. `system.json` records 6339 paths, none missing; no new dead symlinks against the 13 December image; `recab`, `recupdate`, `recboot`, `recguest` and the compiler image are absent.
- Faults found in this image, fixed in builder `4554fdb`, not rebuilt: programs from `recipe --system install` are on PATH only in a login shell; os-release names AcornOS addresses and `REC_DESKTOP=lxqt`.
- Not tried: Docker, Railway. No registry has the image. No publish steps taken.

## Decisions and limitations
- Same digest in releases asset and GHCR (approved 2026-12-13).
- Long builds/publishes only on explicit permission.

## Delivery strategy
- Working branch: `master` (superproject); submodules on their `.gitmodules` branch
- Intended base: not applicable (no PRs)
- Pull request: not intended
- Planned commits:
  1. manifest + publish + GHCR wiring
  2. host verification docs/tests
  3. website/docs wording
- Actual commits: pending

## Review policy and outcome
Checkpoint: stop after evidence, request human review. Gate stays in `gates-todo/` until accepted.
