---
name: systems-performance
description: >-
  Use when optimizing wall-time, throughput, latency, I/O, memory, or startup
  speed of systems software (Rust, C/C++, Linux tools, package managers,
  sandboxes, installers, builders, or desktop front ends). Enforces
  upstream-first assumption challenging, pass-count and speed-of-light math,
  off-CPU/syscall awareness, and behavior-preserving architectural overhauls
  over leaf micro-tuning.
---

# Systems Performance Engineering (Upstream-First)

Most 10×–100× wall-time wins in systems software come from overturning **one upstream architectural assumption** that forced every downstream layer to copy, archive, unarchive, re-hash, fsync, or serialize work — without changing externally observable behavior.

Never start by micro-optimizing inside the function you were pointed at. First ask why that work exists at all.

## Core Procedure

### 1. Trace End-to-End & Question the Upstream Boundary
Before editing a hot loop, trace one complete user operation across binary, IPC, and repository boundaries from input to durable state:

- **Build the Pass & Barrier Ledger** for a realistic payload (e.g., 2.5 GB rootfs, 640 RPMs, 20,000 files):
  - `byte_read_passes = total_bytes_read / unique_payload_bytes`
  - `byte_write_passes = total_bytes_written / unique_payload_bytes`
  - `syscalls_per_item = total_syscalls / item_count`
  - `barriers_per_intent = (fsync + syncfs) / user_command`
  - `spawns_or_handshakes = (subprocesses + TCP/TLS_handshakes) / user_command`
- **Challenge every multiplier > 1×.** Whenever data is read twice, written twice, packed into tar just to be unpacked on the same machine, hashed after writing instead of during writing, or synced `2N` times for `N` items, identify the **upstream contract** forcing it:
  - *Can an isolation boundary use a read-only bind mount / mount namespace instead of copying or tarring a tree?*
  - *Can an immutable content-addressed store (`sha256/<hex>`) replace per-run tar snapshots so blobs are verified once and hardlinked/reflinked everywhere?*
  - *Can a manifest/receipt delta check run **before** downloading, decompressing, or staging unchanged bytes?*
  - *Can immutable package payloads live outside profile generations so switching a generation rewrites 10 symlinks instead of relinking 50,000 files?*
  - *Can `N` changes share one journal + `syncfs` commit instead of `N` serial transactions?*
- **Propose bold upstream overhauls** whenever an upstream assumption poisons downstream performance, as long as safety, confinement, crash recovery, and user-visible semantics hold.

### 2. Compute the "Speed-of-Light" Physical Floor
Calculate the back-of-the-envelope hardware minimum across the four resources (**Network, Disk, Memory, CPU**):

- Wire floor: `changed_bytes / link_bandwidth + min_RTTs`
- Storage floor: `unique_bytes_written / disk_seq_bandwidth + min_durability_flushes × flush_latency`
- CPU floor: `compressed_bytes / codec_throughput` or `hashed_bytes / sha256_throughput`

Compare actual wall-time against this physical floor. A 20× gap is an architectural multiplier, never a missing `Vec::with_capacity`.

### 3. Characterize Off-CPU vs. On-CPU Time
Systems tools (installers, package managers, builders, VM/container launchers) typically spend **70–95% of wall-time off-CPU**, invisible to CPU-only flamegraphs:

- **Off-CPU culprits:** `syncfs`/`fsync` barriers, serial network/TLS handshakes, single-threaded ptrace/IPC supervision, fixed `sleep()` poll loops, `-j1`/`-j2` concurrency caps, sequential subprocess chains, lock contention.
- **On-CPU culprits:** single-threaded decompression (`zstd`/`xz`/`gzip`), serial SHA-256 hashing over multi-GB trees, repeated interpreter/AST compilation, quadratic scans or full-tree `BTreeMap`/`Vec` cloning.

See [references/linux-rust-tactics.md](./references/linux-rust-tactics.md) for concrete Linux/Rust diagnostic commands and implementation patterns.

### 4. Apply Fixes Strictly Down the Payoff Hierarchy

1. **Tier 0 — Eliminate Work & Overturn Upstream Assumptions (10×–1,000×)**
   - Delete whole passes: skip unchanged files (`untouched`) before staging/dressing; skip cache/index rebuilds (`ldconfig`, desktop/icon caches) when changed paths cannot affect them; compare manifests before fetching or unpacking payloads.
   - Replace serialize-across-boundary (`write_tar` → disk → `read_tar`) with same-filesystem `rename`, `hard_link`, `FICLONE` reflink, or read-only mounts.
2. **Tier 1 — Remove Serialization & Concurrency Ceilings (4×–16×)**
   - Decouple artificial concurrency caps (e.g., build `JOBS` coupled to sandbox vCPU count; sequential GUI/CLI read queries that can run concurrently and merge in deterministic order).
   - Pool HTTP/TLS connections per worker thread and use **work-stealing** (`AtomicUsize` index) rather than static chunking so one large item never strands idle workers.
   - Decompress/unpack independent archives in parallel into same-FS staging directories, then replay/link metadata in deterministic order.
3. **Tier 2 — Collapse Syscalls & Stream Single-Pass I/O (2×–10×)**
   - **Tee-hash in flight:** compute SHA-256 while downloading or copying; never write bytes to disk and read them back to verify. Remember verified `(dev, ino, size, mtime, ctime)` digests in-process.
   - **Eliminate `O(N × depth)` path walks:** memoize verified ancestor directories (or walk via `openat` / `O_PATH` dirfds) instead of re-`lstat`ing `/usr/share/...` from root for each of 20,000 files; reuse `walkdir::DirEntry::metadata()` instead of calling `symlink_metadata` again; operate on open descriptors (`File::set_permissions`, `fchown`) instead of path syscalls.
   - **Batch durability:** group writes behind one phase barrier or batched `sync_files`, never per-file `fsync`; replace fixed 20–250 ms poll sleeps with `2 ms → 25 ms` exponential backoff (or event/fd wakeup).
4. **Tier 3 — Data-Oriented Layout & Allocation Discipline (1.2×–3×)**
   - Size stream buffers to `256 KiB–1 MiB` (especially across compressed streams or supervised domains where 8 KiB buffers multiply syscall traps by 128×).
   - Count or stream serialization (`serde_json::to_writer`) instead of allocating multi-MB temporary `Vec<u8>`s; extract narrow lookup tables instead of `.clone()`ing 20,000-entry maps.
5. **Tier 4 — Instruction/Loop Micro-Tuning (< 1.2×)**
   - Touch only when Tiers 0–3 are exhausted and a profiler proves a CPU-bound leaf loop.

## Invariants & Workspace Rules

- **Behavior-preserving means contract-preserving:** Never buy speed by weakening TLS/hash verification, symlink-confinement checks, deterministic output ordering, or crash-recovery durability — redesign the boundary so the guarantee is upheld in **one** pass instead of four.
- **Respect workspace rules (`AGENTS.md`):**
  - Do **not** add unit tests (prohibited across LevitateOS except inside `tools/ginux`).
  - Do **not** start long OS/ISO/EROFS/kernel builds or VM runs without explicit user permission; write all planned changes first, verify with fast `cargo check` / `clippy` / targeted CLI or existing-environment checks, and state clearly what remains unbuilt.
  - Do **not** add mandatory process bureaucracy or decision matrices.
  - Respect external upstream ownership (`tools/ginux` leads upstream; follow `upstream-pr` when preparing upstream PRs).
  - Never leave a dirty tree: commit with `git commit -s` straight to `master`/`main` (submodules first, then superproject pointers) and push.
