# STATUS

Product: AcornOCI (named 2026-12-14; built with `cargo xtask build container acorn`)

Active skill: hdae-development
Skill path: .agents/skills/hdae-development/references/hdae-method.md
Reload after context shift: required
Active gate: 2-container-release (build+test half authorized and running; manifest/publish/GHCR wiring later)
Last evidence: `sources collect acorn` COMPLETED detached (sources.json 04:18, complete:true, missing:[]); `cargo xtask build container acorn` relaunched detached as user unit `acorn-container-build` (verified active/running). Gate-1 source on master via parallel sweep (contract 140d4ee, builder f1a9d61, byte-identical to my work); hdae ledger pushed.
Open decisions or limitations: collect running detached; tree still holds the parallel session's ACTIVE edits (tools/gui, tools/recipe, tools/recweb incl. deletions, Cargo.lock) — not mine, not committed; no publish/upload steps — `release sources` (upload half) and `mirror sync` (push) excluded, need separate owner call
Exact next action: on collect completion, rerun `cargo xtask build container acorn`, then podman smoke test

## Gates
- `hdae/gates-done/1-container-product.md`: accepted 2026-12-13
- `hdae/gates-todo/2-container-release.md`: active (build+test half)
