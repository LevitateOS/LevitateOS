# Plan: AcornOS container

## Strategy
Small direct changes in the existing owners, Base flavour reuse, no new framework.
Source-ready without building: edits + `cargo check`, no ISO/boot/VM builds until the owner says build.

## Gate map
1. `1-container-product` (checkpoint): contract `ProductId::Container` + builder container prepare/pack (filter + OCI layout) + `xtask build container acorn` wiring. Depends on nothing. Proves the bytes exist locally.
2. `2-container-release` (checkpoint): `release.json` `container` entry + `release publish` upload + GHCR push + host import test (`podman`/`docker` import, `sh`, `os-release`, no-recab check) + settled docs wording. Depends on gate 1.

## Dependencies
- Gate 2 needs gate 1's OCI tar + digest identity.
- Both need the AcornOS system part unchanged (same base the ISO uses).

## Conventions
- Working branch: `master` (superproject) + submodule branches per `.gitmodules` (`distro-contract: master`, `distro-builder: main`). No new branches, no PRs.
- Commits: coherent, working steps; submodule first, then superproject pointer in the same commit pathspec.
- Verification: `cargo check -p distro-contract -p distro-builder -p xtask` and contract tests where seconds-cheap; no `build release`, no VM scenarios, no `gh workflow run`.
- Stopping point gate 1: source ready, unbuilt, committed; report `cargo check` evidence and ask for gate 1 review before gate 2.
