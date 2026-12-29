---
name: levitate-publish
description: >-
  Use when onboarding a new LevitateOS/AcornOS/EmberOS `rec*` repository so it
  is publishable-ready, building or publishing prebuilts or kernels, shipping a
  single program or Firefox update via `cargo xtask release app-update`,
  publishing a full OS release via `cargo xtask release publish`, or maintaining
  channels, signing keys, revocations, source mirrors, and release withdrawals.
---

# LevitateOS Publishing Skill

Route every publishing task through the single workflow below. Detailed
command sequences, checklists, and refusal rules live in
[references/release-checklist.md](./references/release-checklist.md); read-only
preflight checks live in [scripts/preflight.sh](./scripts/preflight.sh).

## Non-Negotiable Safety Rails

1. **Explicit owner go before publishing.** Never run an image build, kernel
   build, prebuilt upload, `release publish`, `release app-update`, website
   deploy, or `recipe index` unless the owner explicitly asked for it.
2. **Never run `recipe index` mid-release.** Between the first image build of a
   release and its publication, installed systems still read `recipes/index.json`
   live; wait until step 10 after publishing.
3. **Dry-run first.** Run `--dry-run` (and `RELEASE_TRY_DIR=<dir>` for risky
   changes) before every live `release publish`, `release app-update`, or
   `release withdraw`.
4. **Never expose or bypass secrets/gates.** Never print private keys,
   passphrases, or tokens. Pass `--allow-*`, `--promote-without-sources`,
   `--break-trust-of`, or `--no-security-contact-check` only with an explicit
   owner decision and accurate reason string.
5. **Commit order and tree hygiene.** Always commit and push submodules first
   (`git commit -s -m "..." -- PATHS`), then update superproject pointers on
   `master`. Never use `git add -A`, and leave other agents' uncommitted files
   alone.
6. **Say honestly how far a fix has come.** Pushed is not delivered: state
   clearly whether a change is pushed, built, published, or installed.

## Route the Request

| Goal | Primary command(s) | Checklist section |
|---|---|---|
| Make a `rec*` repo publishable-ready | `./scripts/preflight.sh --repo tools/<name>` | [1. Publishable `rec*` Repo Checklist](./references/release-checklist.md#1-publishable-rec-repo-checklist) |
| Publish a prebuilt or kernel | `cargo xtask prebuilt build\|publish`, `kernel publish` | [2. Prebuilts & Kernels](./references/release-checklist.md#2-prebuilts-and-kernels) |
| Update one program or Firefox between OS releases | `cargo xtask release app-update <distro> <name>` | [3. Single Program & Firefox Updates](./references/release-checklist.md#3-single-program-and-firefox-updates) |
| Ship a full OS release | `cargo xtask build release` -> `gate` -> `release site` -> `release publish` -> website deploy -> `recipe index` | [4. Full OS System Release](./references/release-checklist.md#4-full-os-system-release) |
| Maintain channels, keys, sources, notes, or withdrawals | `status`, `refresh`, `resign`, `revoke`, `sources`, `withdraw`, `--notes-only`, `release recipe` | [5. Channel, Key & Trust Maintenance](./references/release-checklist.md#5-channel-key-and-trust-maintenance) |

## Quick Preflight

Run the read-only helper before starting:

```sh
.agents/skills/levitate-publish/scripts/preflight.sh --repo tools/<name>
.agents/skills/levitate-publish/scripts/preflight.sh --release
```

## Stop and Hand Back If

- `app-update` refuses with **case 1** (distribution packages/kernel/boot),
  **case 2** (new/removed system part or `/etc` change), or **case 3**
  (incompatible libraries/older release) — it needs a system release, not a
  single-program update.
- `UPDATE-NEEDS` names another program that has not been published yet for the
  oldest target serial (`--from-serial`) — publish that dependency first.
- `release status` reports a channel or `programs` list with fewer than 10 days
  left, or mismatched serials — inspect before publishing anything new.
- `sources.json` is incomplete, `licences_complete` is `false`, or
  `mirror check --upstream` reports missing pinned files.
- `levitate-release-key` is missing, not root-owned, or writable by non-root.

## Authoritative Docs

- [docs/release-runbook.md](../../../docs/release-runbook.md) — exact release steps
- [docs/release-engineering.md](../../../docs/release-engineering.md) — formats, channels, mirror, source offer
- [docs/own-programs-as-packages.md](../../../docs/own-programs-as-packages.md) — `PROGRAMS` vs `GROUPS`, signed `programs/index.json`
- [docs/release-keys.md](../../../docs/release-keys.md) — `levitate-release-key`, offline signing, rotation, revocation
- [docs/recipe-standalone-release.md](../../../docs/recipe-standalone-release.md) — standalone `recipe-pm` releases
