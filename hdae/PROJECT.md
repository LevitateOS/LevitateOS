# AcornOCI, the container system

## Intent
Ship AcornOCI, an operating system of its own packed as an OCI image for Docker,
Podman, and Railway (named AcornOCI by the owner, 2026-12-14): the same Alpine/musl base that the ISO installs, without A/B, boot, kernel, or
desktop. Runnable as `sh`, not booted as a machine.

## Users
- Developers wanting a small musl userland in Docker/Podman.
- Railway/server users wanting a minimal musl base.
- Release consumers pulling `ghcr.io/levitateos/acornoci` or the signed asset in `LevitateOS/releases`.

## Outcomes
- `cargo xtask build container acorn` produces a reproducible OCI layout tar (`acornoci.oci.tar`) from the same system part the ISO uses.
- The image runs `sh`, carries `/etc/os-release` (`NAME="AcornOCI"`, `ID=acornos`), CA bundle, Recipe, and no recab/A-B state. It leaves out Recipe's 1.3 GB compiler image (human, 2026-12-14); the archive is 125 MB (124,876,288 bytes), built and run on 2026-12-14 (Podman 6.1.4, root and rootless). Recipes that build in Ginux, such as `go`, do not work in the container: Recipe refuses them.
- Release publishes the tar as a signed asset and pushes the same digest to GHCR.

## Scope
- Built from the acorn variant only, minimal base only (Base flavour, `[sources.rootfs_source.base]` + system recipe).
- No recab binary, trial service, A/B state, boot entries, kernel/modules/firmware, live session, install screen, desktop groups, or parts cache.
- Release + GHCR distribution on the one release-engineering track.

## Non-goals
- No LevitateOS container, no desktop-in-container, no Distrobox/toolbox image.
- No compiler image inside AcornOCI (human, 2026-12-14).
- No separate container updater, no registry automation beyond `release publish`.
- No ISO/boot changes, no recab redesign, no Recipe behavior change.
