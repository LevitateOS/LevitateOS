# STATUS

Active skill: hdae-development
Skill path: .agents/skills/hdae-development/references/hdae-method.md
Reload after context shift: required
Active gate: 2-container-release (build+test half authorized and running; manifest/publish/GHCR wiring later)
Last evidence: server restart cancelled collect twice (session-tracked tasks die with the server); relaunched DETACHED as user systemd unit `acorn-sources-collect` (MainPID verified active/running) — survives opencode restarts; store already 943→1576 files and growing. Progress is cumulative (store files persist; any rerun resumes).
Open decisions or limitations: collect running detached; tree still holds the parallel session's ACTIVE edits (tools/gui, tools/recipe, tools/recweb incl. deletions, Cargo.lock) — not mine, not committed; no publish/upload steps — `release sources` (upload half) and `mirror sync` (push) excluded, need separate owner call
Exact next action: on collect completion, rerun `cargo xtask build container acorn`, then podman smoke test

## Gates
- `hdae/gates-done/1-container-product.md`: accepted 2026-12-13
- `hdae/gates-todo/2-container-release.md`: active (build+test half)
