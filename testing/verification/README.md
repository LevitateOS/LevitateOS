# Verification ledger

What was proven for each release, committed so people and the website can cite
it. Design: `docs/production-readiness-designs/21-testing-and-ci.md`, part 5.
Nothing here is written by a scheduled run; the owner records and commits.

| Folder | Written by | What it holds |
|--------|------------|---------------|
| `gate/<os>-<version>.json` | `cargo xtask gate record --report <id>` | the summary of the release-level gate report that passed the release: report id, commit, kind, ISO sha256, serial, each cell's status and evidence, facts, overrides |
| `hardware/<os>-<version>/<machine>.md` and `.collect.txt` | `cargo xtask gate record-hardware` | a filled `testing/hardware/checklist.md` and the collector's report, per machine |
| `recipe/<version>.json` | the Recipe release (topic 08) | Recipe's e2e and standalone results for a Recipe release |

The gate keeps its last 14 reports under `~/.local/state/levitate-gate/reports/`
and never deletes one that an entry in `gate/` names. `cargo xtask release
publish` reads `hardware/` (see `testing/hardware/README.md`).
