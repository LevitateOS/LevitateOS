# STATUS

Product: AcornOCI (named 2026-12-14; built with `cargo xtask build container acorn`)

Active skill: hdae-development
Skill path: .agents/skills/hdae-development/references/hdae-method.md
Reload after context shift: required
Active gate: 2-container-release (build and Podman test passed 2026-12-14; release wiring, Docker and the human review remain)
Last evidence: image built 2026-12-14, 124,876,288 bytes, run in Podman 6.1.4 with and without root; see the gate file
Open decisions or limitations: two faults fixed in builder `4554fdb` but not in the built image; recipes that need Ginux are refused in the container; no publish or registry steps taken, each needs the owner's yes
Exact next action: wait until recmcp and the Recipe changes are pushed, ask the owner for one rebuild that covers them, then repeat the Podman checks

## Gates
- `hdae/gates-done/1-container-product.md`: accepted 2026-12-13
- `hdae/gates-todo/2-container-release.md`: active (build+test half)
