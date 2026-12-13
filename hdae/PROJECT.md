# AcornOS container image

## Intent
Ship AcornOS as a minimal OCI container image for Docker, Podman, and Railway:
the same Alpine/musl base that the ISO installs, without A/B, boot, kernel, or
desktop. Runnable as `sh`, not booted as a machine.

## Users
- Developers wanting a small AcornOS userland in Docker/Podman.
- Railway/server users wanting a minimal musl base.
- Release consumers pulling `ghcr.io/levitateos/acornos` or the signed asset in `LevitateOS/releases`.

## Outcomes
- `cargo xtask build container acorn` produces a reproducible OCI layout tar from the same system part the ISO uses.
- The image runs `sh`, carries `/etc/os-release` (`ID=acornos`), CA bundle, Recipe, and no recab/A-B state.
- Release publishes the tar as a signed asset and pushes the same digest to GHCR.

## Scope
- AcornOS only, minimal base only (Base flavour, `[sources.rootfs_source.base]` + system recipe).
- No recab binary, trial service, A/B state, boot entries, kernel/modules/firmware, live session, install screen, desktop groups, or parts cache.
- Release + GHCR distribution on the one release-engineering track.

## Non-goals
- No LevitateOS container, no desktop-in-container, no Distrobox/toolbox image.
- No separate container updater, no registry automation beyond `release publish`.
- No ISO/boot changes, no recab redesign, no Recipe behavior change.
