# Architecture: AcornOCI

## Existing owners (do not duplicate)
- Products/registry: `distro/contract/src/registry.rs` (`ProductId`, `ALL`, `is_iso`, `flavour`, `scenarios`), artifact names in `distro/contract/src/schema.rs`.
- Builder layout: `distro/builder/src/product.rs` (`ProductBuild`), `pipeline/products.rs` (`prepare_product`, `prepare_system`), `pipeline/live_tools.rs`, `parts.rs`, `release.rs` (ISO combiner), `update_release.rs` (release archives + `release.json`).
- CLI surface: `distro/builder/src/cli.rs` + `bin/workflows/build.rs` + `artifacts.rs`, driven by `xtask/src/tasks/build.rs` + `xtask/src/cli.rs`.
- OCI writing: Recipe/Ginux OCI writer (`tools/recipe` `image.rs`, `ginux-oci`); release already ships `base.tar.zst` via `levitate_recipe::target::write_tar`.
- Release track: `docs/release-engineering.md` (manifest, `release publish`, channel, GHCR to be added as transport only).

## Container product shape
- New `ProductId::Container`: Base flavour, prepared-not-ISO, no live session, no install screen, no scenarios, built from acorn only (refused for `levitate`).
- Reuses the same `system` part (same rootfs recipe tree) the ISO installs; overlay is empty.
- Container filter on the prepared tree before packing:
  - keep: `etc/os-release` (`NAME` and `PRETTY_NAME` become AcornOCI, `ID` stays `acornos`), CA bundle, `/bin/sh`, Recipe + `rec*` base tools except recab, release recipes, licences. The `root-reference` and `minimal-reference` of Recipe's runtime and `minimal.oci.tar` stay.
  - drop: kernel modules (`usr/lib/modules`), firmware (`lib/firmware`, `usr/lib/firmware`), boot/UKI/loader bits, `usr/lib/recab/*` state, trial units, `recab` binary + GUI launchers, live/test hooks, EROFS markers, `usr/share/recipe/runtime/compiler.oci.tar` (1.3 GB; human, 2026-12-14).
  - no A/B: single root, no slot marker, no `recab` at all (approved: not present-inert).
- OCI layout: one layer from the filtered tree (`write_tar` bytes), `config.json` with `architecture: amd64`, `os: linux`, `Env PATH`, `Cmd ["/bin/sh"]`, OCI annotations (org.opencontainers.image.* with LevitateOS URLs, version/serial/digest).
- Identity is the manifest digest (like Recipe runtime images), recorded in `release.json` as `container: {url, sha256, size, digest}`.

## Invariants
- Recipe owns software: nothing burned in above the minimal base; desktop stays Recipe-installable.
- `dnf`/`apk` never run on the installed/container system.
- No branches: work on `master`/`main` per `.gitmodules`; submodule first, then superproject pointer in the same commit pathspec.
- Long builds only on explicit permission; verification here is `cargo check`/typecheck plus host-side import test, not ISO/boot builds.
- Settled wording only: "independent, built from Alpine packages", no "based on", no trial/sealed language.

## Decisions
- No recab at all in container (human, 2026-12-13), not present-but-inert.
- GHCR (`ghcr.io/levitateos/acornoci`) + `LevitateOS/releases` asset, same signed digest (human, 2026-12-13).
- The product is AcornOCI, an operating system of its own, not a form of AcornOS (human, 2026-12-14).
- The image leaves out Recipe's compiler image, `usr/share/recipe/runtime/compiler.oci.tar` (1.3 GB; human, 2026-12-14). Without it the archive is 124,876,288 bytes (125 MB), built and run on 2026-12-14 (Podman 6.1.4, root and rootless). Kept: `root-reference`, `minimal-reference`, `minimal.oci.tar` (9 MB). Recipe downloads the compiler image on first use (`ensure_layout`), so the image the `root-reference` names must be published (`cargo xtask prebuilt publish-runtime`) before release.
- Two gates with checkpoint review between them (human, 2026-12-13).
