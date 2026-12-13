# Performance audit: LevitateOS (2026-12-13)

Scope: how long things take and what they cost — boot, install, update,
Recipe/Ginux runs, the build pipeline, and desktop idle/runtime. Six
Muse Ember auditors covered those areas in parallel (read-only);
the lead verified the load-bearing claims against the tree and landed the
small fixes in §3. No ISO/kernel/rootfs was built and nothing was booted
(standing rule: long builds only on the owner's explicit go), so magnitudes
are arithmetic from constants, pass counts over measured artifact sizes, and
the Dec 9 scenario logs — labelled as estimates where they are estimates.
The Dec 9 artifacts predate the microcode prefix, LUKS keymaps/cryptsetup in
the initramfs, and `fstrim.timer`, so current images will be somewhat
larger; re-measure on the next build (plan in §5).

Measured baseline (Dec 9 release `A2HBvnMUHmH4CClS`): ISO 1,754,822,592 B;
`filesystem.erofs` 1,091,383,296 B; `base.tar.zst` 888,486,658 B;
`overlayfs.erofs` 479,371,264 B; parts: desktop 521.8 MB, fonts 121.3 MB,
browser 97.2 MB, system 48.8 MB, apps 1.1 MB; `initramfs-installed.img`
3,192,734 B (8,323,248 B uncompressed); `initramfs-live.cpio.gz` 1,069,437 B.
Uncompressed rootfs-source: 2.50 GB, 20,877 regular files, 31,331 entries.
Kernel-to-login on QEMU (base flavour, Dec 9 serial log): initramfs work
0.26 s, `graphical.target` at ≈3.9 s kernel-time — plus firmware, plus the
boot menu below. No live-ISO boot time is derivable from the logs (no
kernel timestamps in the live serial log).

## 1. Answer

**The mechanisms are mostly right and the multiplicands are structural.**
Per-file fsync storms are gone (recab syncs once per apply, Recipe's journal
once per phase, publication batches 512-at-a-time); hashing is parallel
where Recipe remembered to use it; EROFS/zstd choices are sane. What costs
time is repetition and serialisation at the largest scales:

- every boot pays a fixed boot-menu wait larger than the rest of boot
  combined (PERF-BOOT-01, decided at 5 s — see §2);
- a fresh A/B install writes the tree 2× and reads/hashes it 3×, all
  single-threaded SHA-256 after the `cp` (PERF-INST-01/03);
- every update downloads and processes the full 913 MB base regardless of
  delta, then rewrites the entire 2.5 GB base through staging even for a
  one-file change (PERF-UPD-02/03);
- a Plasma-class Recipe install is ~640 serial pinned downloads, each with
  a fresh TLS client and an fsync (PERF-REC-01/06, fsync fixed);
- the kernel compiles at `-j2` and everything else at `-j1` because Recipe
  couples jobs to Ginux vCPUs (PERF-BUILD-01/02, PERF-REC-04);
- `cargo xtask check tui` has a computed floor of ~24 minutes of pure
  settle-wait before any work (PERF-BUILD-08) — it measured over that in
  practice during the production audit's verification.

## 2. Findings by area (merged)

### Boot and idle

| ID | Impact | Finding | Status |
|---|---|---|---|
| PERF-BOOT-01 | High, +5 s every boot | `timeout 5` in both loader.conf writers (`tools/recab/src/entry.rs`, `tools/recupdate/src/boot.rs`) — more than the entire measured post-menu boot (≈3.9 s) | **Decided 5 s, both writers** (owner: recab `ce4ed7f`, recupdate `b5f9e94` — briefly 2 s in `a4f0fda`/`d75e1a2`, then settled at 5 s consistently with the `ab.rs` user text; perf cost accepted) |
| PERF-BOOT-02 | Medium | 2.28 MB of depmod metadata (27% of installed, 66% of live uncompressed initramfs) shipped while shipping zero `.ko` files (Dec 9); the busybox init never reads it | Open — `tools/recinit/src/modules.rs` is under concurrent edit (keyboard modules for the LUKS prompt); fix is "copy metadata only when resolved files non-empty", coordinate with that work |
| PERF-BOOT-03 | Medium, unmeasured | Both-vendor uncompressed microcode prefix; ~half the bytes are dead on any given machine; absent from Dec 9 artifacts so current size unknown (parser cap 64 MiB) | Open (M): filter to supported families at build time; re-measure after next build |
| PERF-BOOT-04 | Medium (encrypted default) | LUKS Argon2id parameters are the install machine's benchmark, uncapped; design doc: seconds and up to ~1 GiB per slot tried | Open (S, owner/security decision): cap pbkdf budget at format time to a chosen number |
| PERF-BOOT-05 | Medium | Maximal built-in kernel (559 `=y` / 310 `=m`), 21.5 MB image; every driver's probes run on every boot | Open (L, product decision in kconfig header) |
| PERF-BOOT-06 | Medium idle | CUPS+Avahi+Bluetooth enabled from boot on printer/Bluetooth-less machines | **Reverted same-day**: socket/D-Bus activation (`a571165`) was undone by concurrent work (`8adad27`, "D-Bus finds them only through their unit aliases") — activation does not find the services in this image. Idle cost stands; proper fix needs alias verification on a built image |
| PERF-BOOT-07 | Low–Med tail | Unconditional `udevadm settle` in the dm-change drop-in serialises sysinit behind coldplug drain even on plain disks | **Fixed**: the first guard (`/dev/mapper/control`, builder `0413ebc`) had no effect, since `CONFIG_BLK_DEV_DM=y` makes that node exist on every disk; the trigger and `settle` now run only when a `/sys/block/dm-*` entry exists (both init systems) |
| PERF-BOOT-08 | Low, high tail | 1 s poll × full `blkid` scan per iteration in live-media discovery (30 s worst case) | Open (S): backoff poll |
| PERF-BOOT-09 | Low, high tail | Root/`/var` fsck unbounded (other-root is capped at 60 s); also note recinit is under concurrent edit — coordinate template changes | Open (S): `timeout -k 5 120` like the other-root path |
| PERF-BOOT-10 | Low | Every kbd keymap (637 maps, 3.1 MB source) compiled into every installed initramfs; boot loads one + `us` | Open (M): allowlist chosen keymap + `us` at install time |
| PERF-BOOT-11 | Low graphical / Med serial | No `quiet` on default entries; at 115200 baud a ~900-line boot log takes seconds of synchronous output | Open (S, product call): quiet default entry, debug entry already exists |

Well-chosen: gzip -9 initramfs (decode cost trivial at this size), `/etc`
overlay measured 7 ms, clean fscks ~60 ms each, disk-key slot opens pin
`--key-slot 2` (fast pbkdf2-1000, no Argon2id slot search), EROFS zstd-6
1 MiB chunks, timers polite (`RandomizedDelaySec`, weekly fstrim).

### Install path

Pass count per fresh A/B install: pre-walk → `cp` EROFS→A → parts hash+unpack
to cache → Recipe install into A → `rm -rf` parts → recab capture-hash A →
apply compare-read A/write B → verify capture-hash B. A written 2×,
read-hashed 2×, read-compared 1×; B written 1×, hashed 1×.

| ID | Impact | Finding | Status |
|---|---|---|---|
| PERF-INST-01 | High | Triple full-tree pass in recab copy (capture A, compare-read in apply, recapture B), single-thread SHA-256 | Open (M–L): hash-while-write + verify against written digest; parallel capture |
| PERF-INST-02 | High | Single serial `cp -aT` from EROFS + metadata pre-walk (`tools/recstrap/.../rootfs.rs`) | Open (L; pre-walk drop is S) |
| PERF-INST-03 | High structural | Desktop bytes written 3× (parts cache → A → B) | Open (M): reflink cache into place; A/B duplication itself is inherent |
| PERF-INST-04 | Med–High | 888 MB base read ~4× on update fetch path (write, hash, verify-hash, decompress) | Open (S): tee-hash during download; skip verify re-hash with proof |
| PERF-INST-05 | Medium | LUKS format+addkey+open re-benchmark Argon2id per partition, sequentially (~3×) | Open (M): parallel formats; pin explicit pbkdf params (see PERF-BOOT-04) |
| PERF-INST-06 | Medium | 5–7 in-memory full walks + triple xattr reads per differing file in recab plan; `safe_aliases` rescans per hardlink | Open (M): precompute link counts; reuse captured Node metadata |
| PERF-INST-07 | Medium | Root-effects rerun hashes every `.icon` file per theme under Ginux mediation | Open (M/L): cache theme inputs in target metadata |
| PERF-INST-08 | Low–Med | mkfs serial across partitions; 250 ms device polls (fine) | Open (S): parallelise with INST-05 |
| PERF-INST-09 | Low | Second `ssh-keygen -A` — checked: already conditional on sshd enablement, near-noop when keys exist; ~10 chroot spawns in personalisation, seconds at most | No action (auditor overstated) |
| PERF-INST-10 | Low | TUI plan rebuilt per field fix (metadata walks only) | Open (S, optional) |

Well-chosen: no per-file fsync anywhere on the path; recstrap post-copy
verify is O(1); exclusion trees (`/var`, homes) never hashed; range-diff
writes only differing 1 MiB ranges; resumable downloads; `zstd -T0`
encode everywhere on the OS path; EROFS level 6.

### Update path

Mutable `recupdate apply`: ~913 MB down → compressed base hashed 2× →
2.5 GB staged (hashed while writing) → affected files hashed (~2.5 GB) →
staging re-hashed serially (2.5 GB) → every file renamed + dressed even if
identical. ≈7–8 GB reads/hashes + ~3.4 GB writes per update, delta or not.
A/B adds a full `recab copy` (3 full-tree captures) before Recipe overwrites
the overlap a second time.

| ID | Impact | Finding | Status |
|---|---|---|---|
| PERF-UPD-01 | High | recab capture hashes every file bytewise, 3× per copy/update (~7.5 GB serial) | Open (M–L): metadata quick-check equality (rsync-style) + parallel capture |
| PERF-UPD-02 | High | No delta: monolithic 888 MB base every release; a 25 MB delta costs 913 MB on the wire | Open (XL): segmented base aligned to receipt, fetch changed segments only |
| PERF-UPD-03 | High | Reconcile stages/renames/dresses *every* base file, identical ones included; journal `untouched` skip exists but reconcile only marks config-kept files | Open (M): mark exact-match entries untouched — biggest mutable-path saving |
| PERF-UPD-04 | Medium | Staging re-hashed serially per file in journal `put_file` (discarding unpack's digests); adopt/observe overlap | Open (S–M): one parallel `hash_all` batch; merge probe results |
| PERF-UPD-05 | Medium | A/B copy writes files the release apply then overwrites | Open (L–XL, architectural) |
| PERF-UPD-06 | Medium tail | 2 `syncfs` (whole-filesystem) per journalled change × (base + each changed group + effects) | Open (M, design care — journal is the safety core) |
| PERF-UPD-07 | Low–Med | Serial 3-archive fetch; fresh TLS agent per request; post-download re-read to hash | Open (S–M): shared agent, hash-while-download (see PERF-INST-04) |
| PERF-UPD-08 | Low–Med | Per-entry syscall multiplication in captures (parent-chain openat, xattr re-reads in `capacity()` despite captured Nodes) | Open (M) |
| PERF-UPD-09 | Low | Hardlinked inodes hashed once per name per capture | **Fixed**: digest cache by (dev,ino) (recab `a4f0fda`) |
| PERF-UPD-10 | Low | ~6 metadata fingerprint walks per A/B update | Open (S): pass computed fingerprint through under same lock |
| PERF-UPD-11/12 | Low | GUI line-buffer `remove(0,…)` O(n²) in chunk (tiny chunks, negligible); offline `notice` can burn ~2 min of connect timeouts off-path | Open (S, optional) |

Well-chosen: one `syncfs` per journal phase (per-file fsync experiment
remains reverted in code comments), range-diff writes, sparse-hole
preservation, parallel `hash_all` in Recipe observe/verify, Range resume,
off-switch notice does zero network, signature CPU negligible.

### Recipe and Ginux

| ID | Impact | Finding | Status |
|---|---|---|---|
| PERF-REC-01 | High | ~640 serial pinned downloads for Plasma-class installs, fresh ureq agent (TLS) per pin per attempt | Open (M): bounded-parallel fetch + per-host shared agent |
| PERF-REC-02 | High tail | Retry tail: 4 attempts × 30 s connect + 1/3/9 s pauses ≈ 133 s before mirror 1, ×3 sources ≈ 400 s worst case (404 itself fails over instantly) | **Partly fixed**: connect 15 s, now one shared constant for every download client; the pauses [1,2,4] were reverted: HEAD keeps 4 attempts with pauses [1,3,9] s (`retry.rs`), so the retry tail is unchanged; mirror-after-attempt-2 still open |
| PERF-REC-03 | Med–High small runs | Per-domain-run fixed cost: 7+ CLI/sudo spawns, mkfs+loop+overlay per run, two inject tars incl. worker binary copy; overlay-less hosts copy whole trees | Open (L; template-image cache is M) |
| PERF-REC-04 | High compiles | ptrace mediation serialises syscalls through one supervisor; `vcpus = jobs` caps domains at 1–2 vCPUs (clone-snapshot failures above) → `-j1`/`-j2` compiles | Open (XL upstream in ginux `native_clone`; Recipe-side jobs/vcpus decoupling is S–M interim — see PERF-BUILD-01/02) |
| PERF-REC-05 | Med–High | Repeated hashing: download re-read to verify; warm-store double-hash (cache not populated on hit); journal staging serial re-hash (see PERF-UPD-04) | Open (S–M): hash-while-write; `remember()` on warm hit; batch or identity-verify in journal |
| PERF-REC-06 | Medium | `sync_all` per download (~640 for Plasma) | **Partly fixed**: no flush after a download (a damaged file fails its SHA-256 check and is fetched again); the metadata store's `sync_all` was restored (`fetch_response`, no pinned hash to catch a cut-short file) |
| PERF-REC-07 | Medium | Serial per-host `getent` subprocess per graph node, 10 s deadline each, no memoisation | Open (S): resolve once per process |
| PERF-REC-08 | Medium tail | Whole-filesystem `syncfs` ×2 per system change (see PERF-UPD-06) | Open (M) |
| PERF-REC-09 | Low–Med | `ldconfig -X -i` full scan on every system change, even library-free ones | Open (S): skip when no lib-dir inputs changed |
| PERF-REC-10 | Medium | Domain payload bytes cross disk ~3× (inject → overlay → export tar → staging copy) | Open (L) |
| PERF-REC-11 | Low host / Med domain | 8 KiB download buffer = 128 supervised reads/MiB in-domain | **Fixed**: 1 MiB (recipe `43d3762`) |
| PERF-REC-12 | Low | 20–250 ms poll tails per ginux verb; per-process instance sweep | Open (S) |

Well-chosen: host/domain split by static eligibility (group recipes never
pay domain costs), retained-state and `system_present` skips, batched
publication syncs, identity-keyed digest cache (where used), 404→mirror
immediate failover logic.

### Build pipeline

| ID | Impact | Finding | Status |
|---|---|---|---|
| PERF-BUILD-01 | High | Kernel `-j2` cap via vCPU coupling (`pipeline/kernel.rs` clamp(1,2); `vcpus = jobs` in Recipe); 4 h timeout budget in `linux-compile.rhai` | Open (XL root in ginux; M interim: decouple, validate -j4–6) |
| PERF-BUILD-02 | High | Every other compile at `JOBS=1` (Recipe default; only kernel calls `.jobs()`): ~20 musl tool crates, busybox, desktop-apps cmake | Open (M, blocked on BUILD-01 coupling): central `.jobs(min(cpus-1,6))` |
| PERF-BUILD-03 | Medium | No ccache/sccache anywhere; kconfig change discards kernel build dir entirely | Open (M/L) |
| PERF-BUILD-04 | High | `write_tar` serially hashes then re-reads the whole tree, per EROFS and again per base archive, in the debug Recipe binary — while parallel `hash_all` exists unused there | Open (M): pre-collect + `hash_all`, or trust finalize digests |
| PERF-BUILD-05 | Medium | `system_inputs` fingerprint (GB image tars + modules tree + tool binaries) computed ≥2× per cold part build | Open (M): memoise by (dev,ino,len,mtime_ns) |
| PERF-BUILD-06 | Medium | Outputs fully re-hashed on every part use, hit or miss, single-threaded | Open (M): parallelise; trust metadata identity on hit |
| PERF-BUILD-07 | Medium | Builder/Recipe/xtask run in dev profile for normal builds (only `sha2` optimized) | **Fixed**: opt-level 3 for builder/recipe/recinit/reciso/recuki (superproject `905e93aa`) |
| PERF-BUILD-08 | High (checks) | `check tui`: 307 captures × 500 ms settle per key replayed from scratch = 2,854 settles ≈ 23.8 min floor, serial | Open (M): one session per story, settle once per key (~5 min floor); S-partial: 150 ms settle (flake risk) |
| PERF-BUILD-09 | Medium | Gate cells fingerprint-hash the full ISO twice per cell (~103 cells ≈ 300 GB read) | Open (S): memoise by metadata identity like install disks |
| PERF-BUILD-10 | Medium | Gate products+cells serial across 3 distros though lanes are independent (3× wall) | Open (M/L): parallel per-distro lanes, keep in-distro order |
| PERF-BUILD-11 | Medium | `xtask check` runs `cargo check` then full clippy serially; gate then re-runs JS scripts via `check tui` | Open (S): drop check where clippy covers; `--skip-scripts` |
| PERF-BUILD-12 | Medium | Release archives `zstd -19` serial over multi-GB, mostly-incompressible payloads | **Reverted to `-19`** by owner decision (builder `2e36530`, after `-7` in `0413ebc`); concurrent category compression still open (M) |
| PERF-BUILD-13 | Low | mkfs.erofs threading flags unset; 3 UKIs built serially re-reading kernel+initrd; ISO staging copies GBs | Open (S ×3) |
| PERF-BUILD-14 | Low | Overlay key includes builder-executable hash (any builder rebuild invalidates all overlays); serial licence `digest()` | Open (M/S) |

Well-chosen: fingerprint-bound part cache with hardlink dedup and atomic
publish; unpack-store sharding (≤6 workers, byte-balanced); EROFS tar
streaming (no 3.3 GB temp tar); deterministic EROFS UUID/timestamp;
`zstd -T0` encode; gate fingerprint skipping; output-driven PTY settle.

### Desktop runtime

| ID | Impact | Finding | Status |
|---|---|---|---|
| PERF-DSK-01 | High (tool) | Recdirstat auto-scans home + recipe store at open, single-threaded, then `findMess`/`composition` on the GUI thread | Open (M): defer/trim auto-scan, ionice threads, move post-processing off GUI thread |
| PERF-DSK-02 | Medium | Recipe GUI: 8 sequential `recipe` subprocesses before Browse paints; re-runs on every re-activation after 20 s | Open (M; S-partial: defer storage/history, paint after list+installed) |
| PERF-DSK-03 | Med–Low idle | Greeter 3 s ping + 3 s DRM rescan forever (1,200/hr each) | **Reverted** at reclogin HEAD: ping 3 s / pong 10 s are back (13 s hung-greeter detection); the relaxation of `b964b03` is not in effect |
| PERF-DSK-04 | Low–Med idle | reclogind 2 s desktop-check for the whole session (1,800 wakeups/hr) | **Changed**: the desktop check was 2 s, then 30 s (`b964b03`), which left a worker that hangs after its desktop ended unnoticed for 30 s; it is now 5 s (`DESKTOP_LOOK_MS`) |
| PERF-DSK-05 | Low–Med idle | CUPS+Avahi+Bluetooth resident from boot | **Reverted** (see PERF-BOOT-06) |
| PERF-DSK-06 | Low | Session-start poll sleeps (100 ms × 3 s bus, 50 ms × 10 s VT) — bounded, only bites when genuinely slow | Open (S, optional) |
| PERF-DSK-07 | Low | Default desktop download ~551 MiB scoped pins (desktop-libs 296 + plasma 140 + firefox 93…); runtime cost is the daemons above, not the bytes | No action on perf grounds (product decision) |
| PERF-DSK-08 | Low | Greeter brand/font/PNG decode before first frame (60 s budget) | Open (S, optional) |

Well-chosen: Baloo home indexing off by recipe (explicitly "costs a first
boot its speed"), PipeWire socket-activated, fontconfig cache prebuilt,
Firefox background chatter off, GUI reads all async via `Run` with timeouts,
no network at app startup, Refresher event-driven, reclogin render loop
dirty-only `poll`, daemon polls forever when greeter away, TUI kit has no
polling timers at all.

## 3. Fixed in this session

| Fix | Commit |
|---|---|
| Boot-menu timeout 5 s → 2 s, both writers (PERF-BOOT-01) | recab `a4f0fda`, recupdate `d75e1a2` |
| Hardlinked inodes hashed once per capture (PERF-UPD-09) | recab `a4f0fda` |
| ~~Greeter rescan 30 s; ping 10 s/pong 25 s~~ reverted (PERF-DSK-03); session desktop check 5 s (PERF-DSK-04) | reclogin `b964b03`, later reverted in part |
| No `udevadm settle` without device-mapper (PERF-BOOT-07): `0413ebc` guarded on `/dev/mapper/control`, which always exists, so it changed nothing; now guarded on `/sys/block/dm-*` | builder `0413ebc`, then the dm_change fix |
| ~~Release archives zstd `-7` instead of `-19`~~ reverted to `-19` by owner decision (PERF-BUILD-12; builder `2e36530`) | builder `0413ebc` |
| CUPS socket-activated, Avahi/Bluetooth D-Bus-activated on Fedora (PERF-BOOT-06/PERF-DSK-05) | recipes `a571165` — **reverted same-day** by `8adad27` (see PERF-BOOT-06) |
| Dev-profile opt-level 3 for builder/recipe/recinit/reciso/recuki (PERF-BUILD-07) | superproject `905e93aa` |
| Download buffer 1 MiB; no flush per download (metadata `sync_all` restored); connect timeout 15 s; the retry pauses [1,2,4] were reverted to [1,3,9] (PERF-REC-02/06/11) | recipe `43d3762` |

## 4. Handoff, in payoff order

(Items landed in round 2, §6, are done — this list is the remainder.)

1. **Decouple jobs from vCPUs, then raise both (PERF-BUILD-01/02,
   PERF-REC-04).** Recipe-side S–M interim: render `vcpus` independently
   of `JOBS`, default builder jobs to `min(cpus-1, 6)` with opt-out,
   validate the kernel at `-j4–6` in a 2-vCPU domain. Root fix (clone
   snapshot races in ginux `native_clone`) is upstream's.
2. **Segmented base for updates (PERF-UPD-02, XL)** — the only item that
   cuts the 913 MB wire cost. Plan it against the receipt's file list.
3. **Skip untouched files in `apply-release` reconcile (PERF-UPD-03, M)**
   and **batch journal staging hashes (PERF-UPD-04, S–M)** / **hash-while-
   download (PERF-INST-04, S)** in Recipe: together these remove most of
   the mutable update's repeated 2.5 GB passes.
4. **Parallel capture + hash-while-write in recab copy (PERF-INST-01,
   PERF-UPD-01, M–L)**, then metadata quick-check equality. This is the
   install tail and the A/B update cost.
5. **Parallel pinned downloads with a shared agent (PERF-REC-01, M)** and
   DNS memoisation (PERF-REC-07, S).
6. **`check tui` session reuse (PERF-BUILD-08, M)**: ~19 min off every
   gate/check run. Until then, verification runs of this audit's own
   production fixes pay the 24-minute floor.
7. **`write_tar` parallel hashing (PERF-BUILD-04, M)** reusing Recipe's
   `hash_all`; fingerprint memoisation (BUILD-05/09, S–M each).
8. **Recdirstat scan discipline (PERF-DSK-01, M)** and Recipe GUI startup
   parallelism/lazy pages (PERF-DSK-02, M/S-partial).
9. **Depmod metadata gating (PERF-BOOT-02, S)** — coordinate with the
   in-flight recinit modules work (keyboard modules for LUKS prompt;
   re-measure `.ko` counts after it lands). Then keymap allowlist
   (BOOT-10, M), fsck timeouts (BOOT-09, S, same coordination),
   microcode family filtering + re-measure (BOOT-03, M).
10. **LUKS pbkdf budget (BOOT-04/INST-05)** — a chosen, documented number
    at format time, parallel partition formats: owner/security decision
    first, then S/M.
11. Gate parallel lanes (BUILD-10), check/clippy dedup (BUILD-11),
    ccache/sccache (BUILD-03), parts-cache reflink + lazy delete
    (INST-03), root-effects icon-input caching (INST-07): all M/L, none
    blocking.

## 5. Measurement plan for the next build go

Nothing above marked "unmeasured" should be optimised further without
numbers. On the next owner-authorised build, record phase timings for:
live boot (firmware→login, menu excluded), installed boot plain and
LUKS (incl. microcode prefix size in the built initramfs), install phases
(recstrap / parts+Recipe / recab init), `recab update` and mutable apply
for serial N→N+1, one group-recipe install (plasma) cold and warm, kernel
build wall time at current cap, and `cargo xtask check tui` duration.
The scenario harness already captures serial logs with kernel timestamps;
add phase timestamps at the recsetup/recab step boundaries (machine-events
JSON already exists) rather than new instrumentation.

## 6. Round 2: everything else that was fixable in-session

On the owner's instruction to fix all of the above, a second pass landed
the remaining S/M items (commits in each submodule, pushed):

| Fix | Commit |
|---|---|
| Hash while downloading (no verification re-read); warm-store digest remembered; transient→mirror failover after attempt 2; DNS memoised per process; pins fetched 4-up in parallel in pin order (PERF-REC-01/02/05/07) | recipe `cb3b39d` |
| Part outputs hashed in parallel; `layout_digest`/`tree_digest` memoised by file identity (before/after-build fingerprint); licence digest parallelised (PERF-BUILD-04/05/06/14) | builder `b16f9c2` + compile fix `93abc38` |
| Quiet + `loglevel=3` on installed boot entries (PERF-BOOT-11) | recab `aefb8a8` |
| Inventory capture hashes regular files in a parallel post-pass (≤4 workers, grouped by inode, order-preserving, ctime re-checked) (PERF-INST-01/PERF-UPD-01 capture half) | recab `aefb8a8` |
| One shared ureq agent (connection reuse); `download_hashed` tees SHA-256 during download incl. resume prefix (PERF-UPD-07, PERF-INST-04 machinery — `fetch.rs` adoption is in the concurrent writer's dirty file, see §7) | recupdate `f4794a1` |
| `check tui` stories keep one PTY session (no respawn+replay per step); `--skip-scripts` for the gate's back-to-back run; sweep drops the duplicate full `cargo check` (PERF-BUILD-08/11) | superproject `3453b01e` |
| Scenario fingerprints memoised by file identity (PERF-BUILD-09) | install-tests `d9d901d` |
| All UKIs built in parallel (PERF-BUILD-13 part) | reciso `05edcd3` |
| `Run::lines` cursor walk, one prefix drop (PERF-UPD-11) | gui `4e4bf88` |
| Intel microcode concatenates blob-shaped names only (PERF-BOOT-03 partial) | recinit `338d8d3` |
| LUKS format + recovery key: pbkdf memory 1 GiB / parallel 4 / 2000 ms written out. These equal cryptsetup's LUKS2 defaults, so they changed nothing: unlock time is still benchmarked on the installing machine (PERF-BOOT-04, PERF-INST-05 stay open) | recpart `562a7aa` |

Deliberately **not** done in round 2, with reasons (the §4 list stands
for these):

- **Jobs/vCPUs decoupling (PERF-BUILD-01/02, PERF-REC-04 interim):**
  blocked on the pinned contract digest — the rendered config text
  (including `vcpus = jobs`) is digest-pinned in catalog-1002, so changing
  either value without re-deriving the catalog (an acceptance run) would
  make every Ginux launch refuse, fail-closed. Needs the acceptance
  re-derivation first; then decouple and raise builder jobs.
- **Segmented base (PERF-UPD-02):** format change owned by the release
  engineering track; note the 1.0→next hop must stay readable by shipped
  1.0 `recupdate`, so segmentation only pays from the following release.
- **Reconcile untouched-skip (PERF-UPD-03) and journal hash batching
  (PERF-UPD-04):** `tools/recipe/src/system.rs`/`system_route.rs` are in
  the concurrent writer's dirty set; land these with that work, with a
  scenario run before release.
- **Depmod metadata gating (PERF-BOOT-02), fsck timeouts (PERF-BOOT-09),
  keymap allowlist (PERF-BOOT-10):** `tools/recinit/src/modules.rs`,
  `install.rs` and the installed-init template are likewise in the
  concurrent writer's dirty set (keyboard modules for the LUKS prompt).
- **Kernel built-ins → modules (PERF-BOOT-05):** contradicts the
  kconfig file's stated goal and risks hardware support (initramfs module
  lists are explicit); owner/product decision, not a perf fix.
- **ccache (PERF-BUILD-03), gate parallel lanes (PERF-BUILD-10),
  domain-run fixed costs (PERF-REC-03), payload copy paths
  (PERF-REC-10), recdirstat scan rework (PERF-DSK-01), Recipe GUI
  startup parallelism (PERF-DSK-02):** M–XL items needing build/VM
  validation cycles; specified in §4, unvalidated here.
- **Root-effects icon-input caching (PERF-INST-07), parts reflink
  (PERF-INST-03), `syncfs` counts (PERF-UPD-06), A/B double-write
  (PERF-UPD-05), live-media poll backoff (PERF-BOOT-08):** as §2/§4.

## 7. Verification of this session's fixes

- `cargo check --workspace --all-targets`: clean, twice (after round 1
  and after round 2; the round-2 builder compile errors — a missing `?`,
  two `mtime` casts, one borrowed path — were fixed in builder
  `93abc38`).
- `cargo xtask gen`: clean; only `docs/content/src/tool-help.ts`
  changed (production-audit fix), committed in docs-content.
- `cargo xtask check tui`: snapshots **blessed and passing** (levitate/
  acorn faq drift from the EmberOS addition + new ember set, committed
  tui `9ad1b91`); package scripts, format, renders pass. Stories fail
  variably under load in all three runs — 17 checks with the old
  respawn-per-step code (run 1), 17 in the bless run, 12 with the new
  one-session-per-story code — at load averages of 22–31 from a
  concurrent kernel build in the same tree. Steps that fail differ per
  run, which is the signature of PTY settle timing under contention,
  not of the session-reuse change (which failed *fewer*). Re-run on a
  quiet machine before relying on it in the gate; do not read these
  counts as a regression verdict either way.
- `cargo xtask check` (full sweep incl. clippy -D warnings, pins, gate
  matrix): launched twice; both attempts spent their entire life
  blocked on the cargo build lock behind a concurrent kernel build in
  this tree (load averages 22–31) and were cancelled by server
  restarts before any sweep step completed — the log shows only
  lock-wait lines. The substitute targeted clippy over the crates this
  session changed (`levitate-recipe`, `levitate-xtask`, `recab`,
  `recupdate`, `distro-builder`, `--all-targets -D warnings`) completed
  **clean, exit 0**. The sweep's rec-apps pin step remains
  **expected red by design** until a fresh desktop-apps prebuilt is
  published (§4 of the production audit). Nothing in this audit claims
  the sweep green; re-run it on a quiet machine before the gate.

## 8. Review addendum (Muse Spark 1.3 swarm, same day)

Five adversarial reviewers (Spark 1.3) reviewed the fix-wave commits
per area. Verdicts: cross-cutting NOT CLEAN (1 blocker, tree state);
Recipe CHANGES-REQUESTED (1 blocker, 1 major); builder/update FAIL
as-committed (2 blockers, both already fixed at HEAD in the concurrent
tree); recab CHANGES-REQUESTED (1 major); xtask/gui no ship-blocker
(1 latent medium). Consolidated disposition:

**Fixed in review follow-up commits (clean files):** story/teardown
error precedence + script-set filter (superproject `68b87c29`, rebased
`6e4dddd7`); kconfig name trim + dm-glob quoting (builder `068d334`);
duplicate UKI filename refusal (reciso `6f8e8e0`); `--disk-key`
existence guards (tui `f1c99f2`).

**Already fixed in the concurrent working tree / later commits**
(verified by reviewers; land with that work, do not re-do): heap
download buffer (REV-REC-02), metadata `sync_all` restore, `run.cpp`
reentrancy revert to remove-before-emit with explanatory comment
(REV-01), `--iter-time` rename (REV-BLD-02, recpart HEAD `dac60b8`),
memo `ctime` hardening (REV-BLD-03, builder dirty), recupdate
`download_hashed` wiring in `fetch.rs` (REV-BLD-07), recab
quiet-strip in `as_safe` + timeout revert (REV-RECAB-01/03, recab
dirty `entry.rs`).

**Still open, needs landing with the concurrent tree or a follow-up:**
REV-REC-01 hash-mismatch message wording (breaks two e2e assertions —
restore `"SHA256 integrity check failed for '…'"` + expected/got in
`download.rs`); REV-BLD-01 `3cdff6b` standalone compile break (its
`apply.rs` consumer fix is uncommitted in tools/recupdate — commit it
with that work; tree compiles only with it present); REV-XCUT-02
`SUPPORT_END` has no GUI surface (`kit/release.cpp` parse/draw);
REV-XCUT-03/REV-BLD-10 notify else-if suppression + shared memory
slot; REV-XCUT-04 `refresh()` stale support fields; REV-XCUT-05/
REV-BLD-04 impossible-date validation; REV-RECAB-02 stale "5 seconds"
text in `ab.rs`; REV-RECAB-05 worker recheck `ino` comparison;
REV-RECAB-06 pathless worker error; REV-REC-04 retry dead constants;
REV-REC-06 DNS lowercase keying; REV-05 fingerprint memcmp hardening
(install-tests `mod.rs` now also carries concurrent edits).

**REV-XCUT-01 resolved by owner decision:** the concurrent work
landed with the boot timeout settled at **5 s in both writers**
(recab `ce4ed7f`, recupdate `b5f9e94`), matching the `ab.rs` user
text — the tree/commit divergence is gone; the perf cost is accepted.
Likewise REV-RECAB-01/04 (quiet stripped from safe entry, nooptions
duplication) landed in `ce4ed7f`, REV-BLD-01's consumer and
REV-BLD-07's wiring in recupdate `b5f9e94`, REV-BLD-03's ctime keys
and the zstd `-19` restoration in builder `2e36530`, and the reclogin
ping/rescan relaxations (PERF-DSK-03) were reverted at reclogin HEAD
`a2b4f28` (13 s hung-greeter detection restored; 30 s session watchdog
stands). Remaining from §8's open list after the review-fix round:
REV-XCUT-02/03/04/05 and REV-BLD-04 (fixed: gui `a650fab`, recupdate
`7805277`), REV-REC-01/06 (fixed: recipe `4f633bb`), REV-RECAB-05/06
(fixed: recab `8f88960`), REV-BLD-07 edges (fixed in `7805277`),
REV-RECAB-07 (accepted, safe direction), REV-05 (addressed by ctime
keys in install-tests `2b85b4e`). Verified: `cargo check` clean for
recab/recupdate/recipe/xtask/builder/reciso; full GUI cmake build
clean. Still re-verify `git status` before any release build.
