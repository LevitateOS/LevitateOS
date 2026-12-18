---
name: perf-audit
description: >-
  Use when auditing a system, workflow, or multi-tool pipeline (boot, install,
  update, Recipe/Ginux execution, image builds, or desktop GUIs) to find where
  wall-time goes and identify the upstream architectural assumptions that cause
  the largest downstream waste multipliers.
---

# Cross-Boundary Performance Audit

Use this procedure when asked to find performance bottlenecks, answer "what do we have to look at?", or audit wall-time across tools and repositories. The goal is to find the **few upstream architectural assumptions** whose removal eliminates 80–90% of downstream work without changing behavior — not a laundry list of 2% leaf tweaks.

## Steps

### 1. Map the End-to-End Critical Path Across Boundaries
Pick the concrete user-visible workflows (e.g., cold/warm package install, multi-package update, OS release apply, A/B copy, domain build, GUI open) and trace every boundary crossing in order across repositories/crates (e.g., `gui` → `recipe` → `ginux` / `recab` / `recupdate` / `recstrap` / `distro-builder`).

Do not stop at a submodule or subprocess boundary — the worst multipliers almost always hide *between* two tools that each look locally reasonable.

### 2. Count Passes, Barriers, and Serialization Ceilings
Verify every claim directly against current `HEAD` source code (constants, loops, syscall sites, and measured artifact sizes/logs). For each workflow, quantify:

1. **Data pass count:** How many times does the same gigabyte of payload cross the wire, user/kernel boundary, decompressor, SHA-256 hasher, tar serializer, or disk? (Write out the chain explicitly: e.g., `download → hash → tar → untar → stage copy → re-hash → rename`.)
2. **Metadata & syscall multiplication:** Where does per-file work scale as `O(N × depth)` or `O(total_installed_files)` instead of `O(changed_files)`?
3. **Durability & sync barriers:** How many `syncfs`, `fsync`, or lock-file cycles fire per user command?
4. **Concurrency & supervision ceilings:** What forces work to run at `1` core (`-j1`/`-j2`, ptrace single-supervisor traps, sequential subprocess chains, static chunking, unpooled TLS connections, fixed poll sleeps)?

Label arithmetic estimates as estimates and measured timings with their artifact/log source. Never run unauthorized long builds just to gather numbers.

### 3. Separate Upstream Root Assumptions from Downstream Symptoms
Group findings into two distinct buckets so downstream band-aids never masquerade as root fixes:

- **Upstream Architectural Multipliers (The 90% Lever):**
  State the exact assumption currently baked into the design, *why* it forces downstream waste, and the behavior-preserving architectural replacement. Format each as:
  - **Current assumption:** what boundary/format/lifecycle rule exists today (with exact `file:line` owners).
  - **Downstream tax:** every pass, copy, tar, hash, sync, or `-j1` cap it forces downstream.
  - **Architectural overhaul:** the upstream contract/format/mount/store change that deletes those passes outright while preserving security, isolation, determinism, and crash-atomicity.
  - **Blast radius & migration constraint:** any digest-pinned catalogs, wire-format compatibility hops (e.g., `N → N+1` updater readers), or upstream repo boundaries (`tools/ginux`) that govern landing order.
- **Surgical Local Fixes (Same-Day Multipliers):**
  Self-contained fixes inside an existing owner (connection pooling, parallel `hash_all`, parallel archive unpack + deterministic replay, `untouched` reconcile skips, directory-walk memoization, poll backoff) that cut wall-time immediately without format or cross-repo changes.

### 4. Rank Strictly by Wall-Time Payoff
Present findings ordered by wall-time saved on real workloads, not grouped by whichever file was easiest to read. Explicitly call out what is **already well-chosen** in the codebase so future work does not regress deliberate design decisions (e.g., reverted per-file `fsync` experiments or owner-decided timeouts).

### 5. Verify & Respect Workspace Guardrails
- Double-check every cited behavior against `HEAD` (check recent commits so fixed items are not re-reported as open).
- Follow `AGENTS.md`: no unit tests (except `tools/ginux`), no unpermitted long builds, no bureaucracy, and commit/push any completed repo artifacts with `git commit -s`.
