# Performance Audit: LevitateOS, AcornOS & EmberOS (2026-12-18)

**Supersedes:** `docs/performance-audit-levitateos-2026-12-13.md`  
**Audit Method:** Read-only cross-boundary code and artifact audit at current `HEAD` (6 parallel domain passes covering Boot & Idle, Install Path, Update Path, Recipe & Ginux Execution, Build Pipeline & Gate, and Desktop GUIs / `recweb` / `reclogin` / `recguest`, cross-verified against current source). Per `AGENTS.md`, no unauthorized long builds or VM scenarios were started; measured artifact sizes and log timings are cited with their source, and arithmetic projections are explicitly marked *(est.)*.

## Baseline Snapshot & Audited Revisions

- **Host environment measured:** 8 cores (`nproc = 8`), `erofs-utils 1.8.10`, host `/usr/lib/kbd/keymaps` (`loadkeys -q -u -b` across 583 unique maps = **12.12 MiB** uncompressed).
- **Release & image measurements:**
  - Dec 9 release `A2HBvnMUHmH4CClS`: ISO `1,754,822,592 B` (1.75 GB), `filesystem.erofs` `1,091,383,296 B` (1.09 GB), `base.tar.zst` `888,486,658 B` (888.5 MB), `overlayfs.erofs` `479,371,264 B` (479.4 MB), `parts-*.tar.zst` `790.2 MB` (`desktop` 521.8, `fonts` 121.3, `browser` 97.2, `system` 48.8, `apps` 1.1 MB), uncompressed `rootfs-source` **2.50 GB** (20,877 regular files / 31,331 entries), Dec 9 `boot.tar.zst` `24.7 MB`, Dec 14 `acornoci.oci.tar` `124.9 MB`.
  - `.artifacts/kernel/{acorn,levitate}/current/` (Dec 7 builds): `vmlinuz` `20 MiB` (Acorn 6.18.63, `2,334 =y / 615 =m`, `/usr/lib/modules` **149 MiB** uncompressed, 9 `.ko` LUKS keyboards `677 KB`), `21 MiB` (Levitate 7.3.4, `2,356 =y / 627 =m`, `/usr/lib/modules` **161 MiB** uncompressed, 9 `.ko` LUKS keyboards `701 KB`); kernel `modules.*` metadata **2,203,205 B (2.10 MiB)** on Acorn / **2,278,024 B (2.17 MiB)** on Levitate.
  - `tools/reclogin/assets/{levitateos,acornos}/backgrounds/*.png`: **3 × `2560×1440` RGB PNGs (1.8–2.45 MiB compressed / 14.75 MiB RGBA each)**; `tools/recweb` 34 embedded assets = **1.1 MiB** raw (`xterm.mjs` 337 KB, fonts 324 KB, JS/CSS ~420 KB).
  - Measured commit improvement (`tools/recipe` `212c388`): desktop root effects cut from **15 min 39 s** (17 GB / 3× root copy in Ginux) to **6–12 s** (native host `RootView` mount namespace).

| Repository | Audited Checkout | Superproject Pin | Notes |
|---|---|---|---|
| **Superproject (`LevitateOS`)** | `70e591fe` | — | Audited at clean commit baseline before adding this doc & `tools/gui` pin |
| `tools/recipe` | `228f2e3` | `228f2e3` | Includes Rounds 1 & 2 (`2b99a12`, `228f2e3`) + `RootView` (`212c388`) |
| `tools/ginux` | `652bc60e` (diffed to `223de663`) | `223de663` | Checkout behind pin by upstream PRs `#441`/`#442`/etc.; `git log --stat 652bc60e..223de663` verified |
| `tools/gui` | `b7efc98` | `ed4abb0` → `b7efc98` | Parallel `RecipeClient::load` (`ed4abb0`) + `query()` dangling-ref fix (`b7efc98`) |
| `distro/builder` | `24ac8c8` | `bf8f7fb5` | Checked-out working tree audited |
| `distro/contract` | `b96da9d` | `21e20729` | — |
| `recipes` | `afb3747` | `7a288638` | Checked-out working tree audited |
| `testing/install-tests` | `8d5fd4e` | `f30698bc` | Includes `MEMO` (`d9d901d`, `2b85b4e`) |
| `tools/recab` | `07f7dd8` | `6153dd8e` | Includes parallel capture hashing (`aefb8a8`, `8f88960`) + hardlink dedup (`a4f0fda`) |
| `tools/recboot` | `361c997` | `361c997c` | — |
| `tools/recguest` | `4cb6360` | `4cb63608` | Zero-overhead blocking virtio-serial agent |
| `tools/recinit` | `ef592b1` | `ef592b1c` | Includes compressed-ucode refusal (`ef592b1`) + LUKS keymaps (`44f1f74`) |
| `tools/reciso` | `6ef2997` | `6ef29978` | Includes parallel UKIs (`05edcd3`, `6ef2997`) |
| `tools/reclogin` | `91d157b` | `91d157b7` | Includes ping/pong restore (`a2b4f28`), `4a87447` backgrounds, `DESKTOP_LOOK_MS = 5000` (`0f2ccb2`) |
| `tools/recpart` | `1b54e97` | `d7d249be` | — |
| `tools/recqemu` | `1c8fc33` | `33e949ff` | — |
| `tools/recshuttle` | `dfe9ef1` | `9db07b9a` | — |
| `tools/recstrap` | `c506d60` | `c506d604` | Includes `recsetup` |
| `tools/recuki` | `d3ba20b` | `d3ba20b0` | — |
| `tools/recupdate` | `e82d4b4` | `e82d4b42` | Includes shared `ureq::Agent` & tee-hash (`f4794a1`, `b5f9e94`, `7805277`) |
| `tools/recweb` | `8b7da59` | `1ce4c71a` | — |
| `tools/tui` | `586ada8` | `512d27f4` | Includes idle-hook test harnesses |

*(All 3 distros — LevitateOS [32 default recipes], AcornOS [35 default recipes], EmberOS [5 default recipes] — are covered where behavior differs.)*

---

## §1. Executive Answer & Delta Since 2026-12-13

Between Dec 13 and Dec 18, targeted engineering wiped out several major bottlenecks:
- **Root effects (`recipe 212c388`):** Moved `effects.rhai` from a 17 GB triple root copy inside Ginux to an unprivileged RO bind-mount namespace on host (`RootView`), cutting desktop root effects from **15m 39s → 6–12 s**.
- **`check tui` (`3453b01e`, `4f16ea94`, `872dbfe1`, `2c4f173c`):** Switched to one PTY session per story + event-driven `LEVITATE_TUI_IDLE`, eliminating the ~23.8 min fixed-sleep floor.
- **`recipe` Rounds 1 & 2 (`2b99a12`, `228f2e3`):** Added thread-local `ureq::Agent` pools, 8-up parallel `fetch_pins`, parallel RPM/APK unpack + hardlink replay, `untouched` skipping in `reconcile`, parallel `hash_all` in `write_tar` and staging, `ldconfig` gating, `DirCache` ancestor memoization, and poll backoff.
- **Image, update & dev velocity:** `opt-level = 3` dev profile for `distro-builder`/`levitate-recipe`/`recinit`/`reciso`/`recuki` (`905e93aa`), `recab` parallel capture hashing + hardlink dedup (`aefb8a8`, `a4f0fda`), `recupdate` pooled TLS + in-flight tee-hash (`f4794a1`, `b5f9e94`), `reciso` parallel UKIs (`05edcd3`), `quiet loglevel=3` on installed default boot entries (`aefb8a8`), and `tools/gui` parallel `RecipeClient::load` (`ed4abb0`, with its `query()` dangling stack-ref fixed in `b7efc98`).

**Yet the 80–90% structural multipliers remain intact.** Across builds, updates, installs, boot, and desktop/web runtimes, the stack still pays multi-gigabyte tar/untar/copy/re-hash chains, `-j1`/`-j2` compile caps, Mode 3 ptrace `mmap`/`munmap` storms, per-transaction `syncfs` storms, 101-way gate memo resets, and live idle/boot polling bugs — **almost all sitting at tool boundaries**.

### 7 Critical Corrections & New Discoveries vs. 2026-12-13

1. **Both `PERF-BUILD-01/02` blockers are GONE:** `tools/ginux@d291c741` + `ce23eea8` + `f4ef72ce` + `223de663` fixed the `CLONE_VM`/`clone3` snapshot race and SMP scaling, **and** `tools/ginux/crates/ginux-contract/src/lib.rs:2704-2730` proves `[resources].vcpus` is **NOT** hashed into `contract_digest()` (Dec 13 §6 was wrong). `core_utilities.rs:159` already runs `.jobs(nproc.clamp(1, 16))` while `kernel.rs` stays capped at `-j2` and every other compile stays at `JOBS=1`.
2. **Live 100% CPU spin bug + 24/7 D-Bus/polkit & disk-crawl storms in `reclogin`:** When paused (VT switch / running session), `reclogin-greeter` (`watch.rs:184-205` + `main.rs:290-342`) spins `libc::poll(..., 0)` forever at **100% of a CPU core**, and when DPMS-asleep keeps probing DRM every 3 s. Meanwhile `reclogind --login-service` runs 5+ D-Bus/logind/polkit RPCs every 5 s 24/7 even when `greeter_away == true`, polls desktop exit every 5 s despite holding a `pidfd`, and walks all of `/var` + `/home` at every boot (up to 60 s, repeating if over budget) even when `guest = off`.
3. **`PERF-BOOT-07` is still broken on default encrypted disks & all AcornOS:** `installed-system.rhai:528` still runs bare `udevadm settle` (stalling behind the entire coldplug queue) whenever `/sys/block/dm-*` exists; AcornOS OpenRC (`:51, 85`) unconditionally enables `udev-settle` + `rc_parallel="NO"`.
4. **`PERF-BOOT-02` & `PERF-BOOT-10` are worse than Dec 13 reported:** `recinit` `44f1f74` added 9 LUKS keyboard `.ko` files (`677–701 KB`) to `INSTALL_MODULES`, breaking Dec 13's suggested "skip `modules.*` when modules empty" fix — even though neither `init_tiny` nor `init_installed` ever runs `modprobe` or reads `modules.*` (**2.10–2.17 MiB** dead). Compiled `.bmap` keymaps measure **12.12 MiB** uncompressed (~4× Dec 13's 3.1 MB source size).
5. **Doomed 2.475 GB disk flush & throwaway ESP copy on updates:** In `release_route.rs:291-372`, `unpack_base` writes 2.50 GB to `/.recipe-apply-release/` and `journal::apply`'s `syncfs` (`journal.rs:1432`) flushes all 2.475 GB of untouched files to disk right before `release::discard` (`:371`) deletes them. On A/B, `copy_locked` (`ab.rs:496-507`) writes 25 MB of old kernel+initrd to `/boot/<id>-b/` (12 FAT32 syncs) right before `update.rs:795-798` deletes those boot entries and steps 3–4 redo both.
6. **`PERF-BUILD-09` memoization is wiped 101× by gate subprocesses:** `xtask/src/tasks/gate.rs:1765-1793` spawns 101 separate `xtask test` processes, wiping `install-tests`'s process-local `MEMO` (`scenarios/mod.rs:1509`) every time → **~79 GB** of 8 KiB ISO hashing (`45 × 1.75 GB`) even when 100% cached, plus ~45 GB `require_preflight` re-hashing, all 1 VM at a time.
7. **`PERF-UPD-11` & `PERF-INST-03` Dec 13 corrections:** `tools/gui/kit/run.cpp:227-232` (`pending.remove(0, end + 1)` before emit) was **intentionally reverted by the owner for dialog reentrancy** — preserve it. On install, `PERF-INST-03` cannot use reflinks on ext4 or across `STATE`/`ROOT_A`; the fix is moving `recipe-install` scratch onto `ROOT_A` + batching transactions.

---

## §2. Top 10 Upstream Architectural Multipliers (The 90% Levers)

Ranked strictly by wall-time / resource payoff across builds, updates, installs, boot, and interactive runtimes.

### U1. Ginux Mode 3 Ptrace Supervision (6-Stop `mmap`/`munmap` Per Path) & `-j1`/`-j2` Compile Serialization
- **Current assumption:**
  - `ginux-host-instance-helper.sh:2059` launches builds in Mode 3 (`supervise_native`, `tools/ginux/crates/ginux-init/src/main.rs:6150`), which traps **every syscall except `sched_yield`** (`supervisor.rs:128-202`) into one single-threaded `wait4(-1)` loop (`main.rs:6461-6495`), stops at **both entry and exit** (`PTRACE_SYSCALL`) on ordinary syscalls (`main.rs:13086-13095`) instead of using `launch_tasks.rs:250-255`'s exit-skip pattern, and on **every single path syscall** (`openat`, `stat`, `statx`, `lstat`, `access`, `unlink`, `mkdir`, `rename`, etc.) runs a **6-stop `mmap(MAP_FIXED_NOREPLACE)` → 8-byte `PTRACE_PEEKDATA`/`POKETEXT` → `filesystem_barrier` → `munmap`** dance (`native_path.rs:55-86, 140-147, 237-246`; same on `clone3` at `native_clone.rs:130-161`).
  - Downstream in `distro/builder`: `pipeline/kernel.rs:250-259` still clamps `.jobs(clamp(1, 2))`, and every other compile caller omits `.jobs(...)` (`JOBS=1` in `tools/recipe/src/inputs/config.rs:97` + `builder/src/recipe/mod.rs:344-348`: `tools.rs:1029`, `release.rs:486`, `desktop_apps.rs:188`, `display_server.rs:42`, `login_screen.rs:134`, `container.rs:134`) even though `core_utilities.rs:159` uses `clamp(1, 16)`. `xtask/src/tasks/kernels/publish.rs:475, 526` uses `nproc/2` and single-threaded `tar -cJf`.
- **Downstream tax:**
  - Every ordinary syscall (`read`/`write`/`brk`/`futex`/`clock_gettime`) pays **2 ptrace stops (~7 host syscalls)**. Every path syscall pays **6 ptrace stops, 2× `mmap_lock` write locks + VMA churn + cross-core TLB shootdowns, 4× signal-mask syscalls, and ~24–60× 8-byte PEEK/POKE traps (~40–80 host syscalls per `stat`/`openat`)** — tens of millions of traps across a kernel or Rust build, serialized on 1 supervisor core.
  - Builds leave **75% (kernel) to 87.5% (tools/desktop/xlibre/busybox) of an 8-core host idle**, inflating `[est]` cold kernel compile (~10–15 min vs ~3–4 min) and prebuilt rebuilds (~45–60+ min vs ~8–12 min).
- **Architectural overhaul (behavior-preserving):**
  1. **Persistently map per-slot `native_path` (and `native_clone`) snapshot pages** per `(mm, slot)` (unmapping only on `exec`/eviction) and overwrite via `poke_tracee_bytes` without `mmap`/`munmap` per call; switch `native_path.rs:55-86` from 8-byte `PTRACE_PEEKDATA` to `process_vm_readv` (`tracee_io.rs:50-66`). Eliminates 4/6 stops, both `mmap_lock` write locks, and TLB shootdowns on every path call.
  2. **Port `launch_tasks.rs:250-255` `PTRACE_CONT` exit-skip** to `supervise_native` for syscalls needing no exit inspection/rewrite. Halves ptrace traps on non-path syscalls.
  3. **Expand seccomp `SECCOMP_RET_ALLOW`** (`supervisor.rs:128-202`) for contract-approved, fd-/memory-safe syscalls (`clock_gettime`, `gettimeofday`, `futex`, `brk`, `munmap`, `madvise`, `lseek`, etc. when audit allows).
  4. **Raise `.jobs(available_parallelism().clamp(1, 16))`** centrally in `distro/builder/src/recipe/mod.rs` and `pipeline/kernel.rs` (since `d291c741`/`223de663` fixed `clone3`/SMP and `vcpus` is absent from `contract_digest`), and use `(nproc - 1).max(1)` + `XZ_OPT=-T0` in `kernels/publish.rs`.
- **Blast radius & migration constraint:** Items 1–3 are upstream PRs to `tools/ginux` (`gmkurtzer/ginux` — keep TOCTOU-free RO snapshot page, reserved address guard `0x6200_0000_0000..`, audit budget semantics, and `scripts/test-native-*.py` tests passing). Item 4 is ~20 LOC across `distro/builder` and `xtask` with zero contract-digest impact once host Ginux `>= 223de663` is used.

---

### U2. Ephemeral Monolithic `files.tar` Disabling `can_move` + Ginux Per-Invocation Shell/Loop/Tar/Polling Lifecycle
- **Current assumption:**
  - Every default `recipe install` (`commands.rs:1715`), every `--system install` producer (`system_route.rs:703-715` passes `--no-activate`, **not** `--no-persist-state`), and every dep run (`backend.rs:328`) runs with `retained = Some(...)` (`persist_state = true`) and `finish.keep = false`. Both `in_out` and `can_move` (`host.rs:417, 431`) require `retained.is_none()`, forcing Recipe to archive `/work + /out` into `export.tar` → move/copy to `g-N/files.tar` → **re-read 100% from disk to SHA-256 (`retained.rs:519`) → `fsync()` (`:556`)** → unpack `out` → and **10 lines later (`launch/mod.rs:705` → `complete():744`) immediately delete `g-N/files.tar`**!
  - Whenever `publication::prepare` (`publication.rs:374-389`) reads an `export.tar`, it writes every unselected `/work` file to `.payloads/N` on disk just in case a later `/out` entry hardlinks it — even though `ginux-oci/src/export.rs:723` **never emits tar hardlinks**!
  - Every Ginux domain run pays 7–8 CLI → **2,508-line bash helper** hops (`trusted_root` ~15–20 `stat` forks/call; `sweep_instances` per verb), `truncate` + `mkfs.ext4` + loop + overlay under global `storage.lock`, 3× `config-merge`, a separate `ginux-helper prune` after every `import` (`recipe-ginux-guard.rs:611`), `script(1)` PTY, `wait_for_instance` (200 ms) + `console_stream_pump` (100 ms) = **~45 host forks/sec** (`ginux-host-instance-helper.sh:1797-1933`), `Injector::parents` re-descending from root per entry (`inject.rs:741-754`), `export.rs` duplicating hardlinks & heap-allocating 64 KiB/file, and `extract.rs:100` calling `sync_all()` on ephemeral `export.tar`.
- **Downstream tax:**
  - Every **host** default install of a ~1.5 GB desktop group (3 GB `/work + /out`) pays **~7.5–9 GB** extra tar/re-read/unpack/`fsync`/delete I/O instead of a ~1 ms `rename()` via `can_move`!
  - Every **Ginux** build pays ~1.5–4 s startup/teardown tax, **~27,000 idle poll forks per 10-min build**, duplicated bytes for LLVM/BusyBox hardlinks, and whole-tar `sync_all()` on scratch exports.
- **Architectural overhaul:**
  1. **In `tools/recipe`:** Do not create `g-N/files.tar` when `!finish.keep` (`install`, `--system install` producers, dep runs) — pass `retained = None` so `host.rs:431` uses `can_move` directly and Ginux extracts `["/out"]` only when `in_out`. When `keep == true` (`--keep`/`build`/`download`), tee-hash `export.tar` during write (`write_snapshot_of`) so `Retained::commit` skips re-reading 3 GB. Only spill `.payloads/` in `publication.rs` if `/work` tar members could actually be link-referenced (or never when `export.tar` contains no `EntryType::Link`). Drop per-`import` `prune` (`recipe-ginux-guard.rs:611`) when no unkept digests exist.
  2. **In `tools/ginux` (upstream PRs):** Move `ginux-host-instance-helper.sh`'s hot lifecycle verbs (`import`/`inject`/`start`/`extract`/`delete`) into a compiled Rust helper with `waitpid`/`poll` stream I/O (zero bash fork storms, zero 45 forks/sec polling, no `script(1)` PTY for non-interactive `--stream-console`); use a pre-formatted sparse `work.img` template / reflink instead of `mkfs.ext4` per run; cache parent dir fds in `Injector::parents`; emit `EntryType::Link` in `export-tree` + hoist 64 KiB buffer; add `--no-sync` (or streaming pipe extract) in `ginux-cli/src/extract.rs`.
- **Blast radius & migration constraint:** Recipe changes are internal to `tools/recipe` (verify `docs/recipe-format.md` §6.5 for ephemeral `!keep` crash behavior). Ginux helper/OCI changes preserve protocol v1 and go upstream to `gmkurtzer/ginux`.

---

### U3. Monolithic `base.tar.zst` Unpack + Doomed 2.475 GB Staging Flush + A/B Throwaway ESP Copy + Unbatched Multi-Group Updates
- **Current assumption:**
  - Every OS release ships one monolithic 888.5 MB `base.tar.zst` (`update_release.rs:401`), and `release::unpack_base` (`release.rs:440-668`) unconditionally decompresses and writes all 2.50 GB (20,877 files) into `<root>/.recipe-apply-release/` *before* comparing against `system.json`. `release_route.rs:332` then calls `journal::apply`, whose `syncfs` (`journal.rs:1432`) **flushes all 2.475 GB of untouched staging files to physical disk** immediately before `release::discard` (`:371`) unlinks them! Also, `system.rs:907-916` fails to mark existing base dirs (~3–4k) `untouched`, so `commit` `dress()`es all of them and `change.json` serializes all 31,331 entries (~10–15 MB × 2 `fsync`s).
  - `release_route.rs:557-593` loops serially over `G` groups (`G=12`), spawning `G` child `recipe` procs (even for unchanged groups), running **`2G` separate `syncfs` barriers**, rewriting 6 MB `system.json` `1+G` times, and re-parsing booted `system.json` `(1+G)`× (`system_route.rs:595`). On A/B, producer outputs land on `/var`, forcing cross-FS copy to Root B.
  - On A/B, `recab update` (`update.rs:789-816`) calls general `copy_locked` (`ab.rs:292-537`), which writes 25 MB of old kernel+initrd to `/boot/<id>-b/` (12 FAT32 syncs) and `runtime::apply_to_other`, **immediately deleted 3 lines later** (`update.rs:795-798`), plus triggers 5–6 redundant `other_record::fingerprint()` walks (`update.rs:839`, `other_record.rs:191, 364, 510`, `proven.rs:286`) under the same `recab.lock`, plus `release::verify` re-hashes 900 MB `base.tar.zst` (`release.rs:210`) + `boot::unpack` re-hashes 25 MB `boot.tar.zst` (`recupdate/src/boot.rs:560`, `recab/src/update.rs:563`).
- **Downstream tax (25 MB base delta + `G=12` groups):**
  - **Mutable:** **925 MB** down → **~3.48 GB** written (**139×** delta) → **~6.90 GB** hashed (**276×** delta) → **`4 + 2G` (`28`) `syncfs` barriers**.
  - **A/B (desktop 4–5 GB root):** adds `3 × R` = **12–15 GB** capture hashing, 5–6× metadata walks (~157k–480k `fstatat`s), cross-FS group copies, 25 MB throwaway ESP writes, and **`5–6 + 2G` (`29–30`) `syncfs` barriers** (+ `/var` `syncfs` per seeded txn). Paid **twice** on `1.0 → 1.1`.
- **Architectural overhaul:**
  1. **Zero-wire-change receipt-guided in-stream unpack (immediate ~2.475 GB write+flush+re-read deletion):** Read `old = system::read_receipt(&target.root)` *before* `unpack_base`. Stream `base.tar.zst` once (tee-hashing to drop `release::verify`'s 900 MB re-read); for each tar member whose receipt metadata and on-disk `len()` match `<root>/<rel>`, compare in lockstep in memory and **skip writing to `.recipe-apply-release/`** on exact match, marking it already observed-and-untouched (deletes 2.475 GB staging write/flush/unlink AND `observe`'s 2.475 GB re-read!). Also mark matching dirs `untouched` (`system.rs:907-916`), strip `untouched` keys from `change.json`, merge `adopt_written` into `observe`, and tee-hash `boot.tar.zst` in `boot::unpack`.
  2. **Batch unchanged-group skip + 1 batched group transaction:** Filter unchanged groups via `sources::Release::carries_same`, produce changed groups into `<root>/.recipe-apply-release/groups/` (same `st_dev` on A/B!), and pass all `&[Payload]` into **one** `system::plan` + **one** `system::apply` (`system.rs:2464` already takes `&[Payload]`!). Cuts `4 + 2G` (`28`) `syncfs` → **4–6**, eliminates `G-1` 6 MB `system.json` cycles, and eliminates cross-FS `/var`→Root B copies.
  3. **Update-aware `copy_for_update` + lock-scoped fingerprint sharing:** Pass `write_boot: false` from `recab update` (`ab.rs:496-507`), pass changed base path set so `recab` skips copying files `apply-release` will immediately overwrite, suppress `recipe`'s `WriteMarks::other-written` under `recab update`, and pass the single final fingerprint to `proven::check_other`.
  4. **Wire-format delta for `1.1 → 1.2+` (`PERF-UPD-02`):** Add optional `base.manifest.zst` + package/prefix-aligned `base_segments` in `release.json` so updated clients fetch only changed segments (~25–60 MB vs 900 MB).
- **Blast radius & wire-compatibility constraint:** Shipped 1.0 `recupdate` (`schema == 1`, `recupdate/src/release.rs:472`) and 1.0 `recipe` (`release.rs:158`) require top-level monolithic `base: {url, sha256, size}` and ignore unknown JSON fields (`release.rs:111`). Release `1.1` **must** keep publishing `base.tar.zst` under `base` for `1.0 → 1.1`; items (1)–(3) require zero wire changes and help `1.0 → 1.1` + `1.1+` immediately, while `base_segments` becomes active for `1.1 → 1.2+`.

---

### U4. `recab` Triple Full-Tree Pass + Single-Threaded Zero-Read-Back / 2 MiB-Per-File Copy + `5×d` `openat` Chains
- **Current assumption:** Both `recab init` (onto proven-empty Root B) and `recab update` run `Synchronization`: Capture #1 (`desired`, ≤4 static-chunked SHA-256 workers, `inventory.rs:102-171`) → 100% single-threaded `apply()` (`sync.rs:869`) → Capture #2 (`observed`) → Capture #3 (`verify`, `sync.rs:981-986`, plus `Inventory::digest()` cloning both full maps & serializing JSON at `inventory.rs:177-194`). On **every regular file**, `apply()` allocates two 1 MiB heap `Vec`s (`sync.rs:826-827`) and **reads back zeroes from the destination (`output.read_exact(&mut present)`, `:835-837`) + `memcmp`s before writing**, then `Operation::Metadata` (`:548-557, 967-971`) re-walks from root (`Root::entry`, `filesystem.rs:30-74`) calling `lstat` 3× and `llistxattr` 2× per entry. `inventory::scan` (`filesystem.rs:30-74, 213-215`) pays `~5×d` `openat`/`close` + `/proc/self/fd/N/name` chains; `capacity()` (`sync.rs:598, 610`) re-stats and `llistxattr`s every file ignoring `self.observed`; `safe_aliases()` (`:706-731`) is `O(H×N)`.
- **Downstream tax:** On ~4.3 GB / 50k–90k desktop files (*est.*): **~12.9 GB** reads + **~4.3 GB** zero read-back + **~4.3 GB** writes + **~8.6 GB** SHA-256 + **~100–180 GB heap alloc+zero churn** + millions of `openat`/`fstatat`/`llistxattr` syscalls, making `recab` copy 2–3× slower than mutable on install and dominating `recab update`.
- **Architectural overhaul:**
  1. **Directory-fd stack walker (`openat(dirfd, name, ...)`)** replacing `Root::entry` root-down traversal (`~5×d → 1` syscall/entry) and pre-indexed hardlink table + metadata reuse from `self.observed` in `capacity()` / `Operation::Metadata`.
  2. **Fresh-copy fast path (when Root B `observed` is empty in `recab init` / `--fresh`):** Single walk creates dirs, records links, queues regular files sorted by descending size → **`min(cpus, 8)` parallel workers** (thread-local 1 MiB buffer) stream `A → B` (zero read-back, sparse hole skip via `SEEK_DATA`/`SEEK_HOLE`), tee-hashing source bytes and setting `fchown`/`fchmod`/`fsetxattr`/`futimens` on the open target fd before close → single `syncfs(ROOT_B)`.
  3. **Incremental update path (`recab copy`/`update`):** Reuse buffer once per `apply()`, skip `read_exact` on newly created/detached files (`detach || m.is_none()`), hash written files/ranges in-flight to **eliminate Capture #3 (`sync.verify`)** (and replace `Inventory::digest()` clone+JSON with direct binary field hashing), and use verified `other.json` + RO-mounted `system.json` metadata quick-check so unchanged Recipe-owned files avoid full re-hashing.
- **Blast radius & migration constraint:** Self-contained inside `tools/recab` (`installation.rs`, `inventory.rs`, `sync.rs`, `filesystem.rs`). Preserves RO Root A, sparse holes, hardlinks, xattrs, and `syncfs` crash recovery before `loader.conf` switches slots.

---

### U5. Install-Path 6-Hop Software Pipeline + Serial 15× Argon2id + Serial `recstrap` `cp`
- **Current assumption:**
  - `recsetup/plan.rs:300-366` places `recipe-install` scratch on `/mnt/var/lib/recipe-install` (`STATE` partition on A/B), forcing `journal.rs:1338` (`p.dev() == md.dev()`) to be **`false`** on A/B; `system_route.rs:2504` then installs all **32 LevitateOS (35 AcornOS) recipes serially** with 32 producer procs + 32 separate 2-phase journal transactions. `recupdate fetch-parts` (`parts.rs:134-205`) runs 5 parts serially with 8 KiB `BufReader`/`io::copy` (`:339`) downloading `.tar.zst` → writing 790 MB → re-reading & unpacking 790 MB → unlinking, then `recipe` `download::from_cache` (`download.rs:236-274`) 8 KiB copies 790 MB again and re-reads all 790 MB to hash.
  - `recpart/src/exec.rs:162, 408-505, 763-790` runs all partition formats serially, and on encrypted A/B runs **15 serial 2 s Argon2id derivations + 6 Argon2id benchmarks** (~30–42 s *est.*) because `luksAddKey(recovery)`, `luksAddKey(disk.key)`, and `cryptsetup open` all unlock slot 0 via passphrase instead of adding/using slot 2 `disk.key` (pbkdf2-1000) or `--volume-key-file`!
  - `recstrap/src/bin/recstrap/rootfs.rs:33, 52-61, 123-147` pre-walks all 31,331 entries in `count()` then spawns single-threaded `cp -aT --preserve=xattr` to decompress 1.09 GB EROFS zstd-6 (2.50 GB out).
- **Downstream tax:** Fresh LevitateOS A/B encrypted desktop install (~1.8 GB desktop / 4.3 GB final Root A *est.*): **~12.8 GB disk writes**, **~25.0 GB reads**, **~4.3 GB zero read-back**, **~14.8 GB SHA-256**, **≥69 `syncfs`**, **≥235 `fsync`/`sync_dir`**, and **~30–42 s** pure serial Argon2id wait.
- **Architectural overhaul:**
  1. Place `recipe-install` scratch on `ROOT_A` (`/mnt/.recipe-install`, falling back to `/var` only if `statvfs(ROOT_A) < 2 GiB`) → unlocks `movable == true` `rename()` on A/B (drops 1.8 GB cross-FS write); skip `journal.rs:1354-1362` re-hash for fresh same-process ephemeral outputs (`-1.8 GB` SHA-256 on both A/B & mutable); batch the 32 recipes into 1 (or category-batched) `system::apply` (`66+ → 2–10` `syncfs`); in `from_cache`, hardlink or use cache path directly (`-790 MB` write + `-1.58 GB` read); stream `fetch-parts` 2–3 concurrently (`TeeReader(Sha256) → zstd::Decoder → tar::Archive` to staging, `-790 MB` disk write & re-read).
  2. In `recpart/src/exec.rs`: add `disk.key` (slot 2) immediately or use `--volume-key-file` in `/run/recpart` + `--key-slot 2` on `luksAddKey(recovery)` & `luksOpen` (cuts 15 → 6 Argon2id runs with **bit-identical** on-disk keyslots, `-18 s` *est.*), and run per-partition LUKS+`mkfs.ext4` pipelines concurrently gated by `max(1, avail_ram_gib / 2)`.
  3. Replace `recstrap` `count()` + single-thread `cp -aT` with an in-process N-thread extractor parallelizing EROFS zstd block decompression across cores.
- **Blast radius & migration constraint:** Self-contained across `recstrap`, `recpart`, `recupdate`, and `recipe`; no on-disk installed format or LUKS slot contract change.

---

### U6. Gate Subprocess Boundary Wiping `MEMO` (~79–124 GB) + Serial 101-Cell VMs + Multi-GB Build Waste
- **Current assumption:**
  - `xtask/src/tasks/gate.rs:1186-1274, 1765-1793` runs all 3 distros × 4 products × 101 `release` cells strictly sequentially (1 VM at a time) and spawns a fresh `xtask test` subprocess per cell — wiping `install-tests`'s process-local `MEMO` (`scenarios/mod.rs:1509`) 101 times. It also calls `fresh::require_current()` up to 12× (`gate.rs:1204`), decompresses 2.5 GB `base.tar.zst` × 3 in `recab_fact` (`gate.rs:1860-1879`) just to check `usr/bin/recab`, and hashes 5 GB product dirs 2–3× serially at 8 KiB (`gate.rs:1542-1574, 1698, 1725`).
  - `os-recipes/linux-compile.rhai:68-70` wipes `kernel-build/` on any kconfig change (no `ccache`/`sccache`), and `linux.rhai:67` runs `cp -RP` on the entire multi-GB `kernel-build/` `.o` tree inside ptrace Ginux (`xtask/src/tasks/kernels/publish.rs:535` doesn't even ship `.o`s!).
  - `distro/builder/src/recipe/tools.rs:1190-1193` passes 1.3 GB `compiler.oci.tar` into Ginux for `install-tools.rhai` to copy; `:1122, 1140, 1144, 197-216` runs `cargo vendor --offline` **~31× per build** (8× on `recstrap` alone) and injects unused `INPUTS.source` into Ginux; `pipeline/source.rs:180` runs AcornOS `licence_files::harvest()` *before* the `:194` `configured` cache check; `update_release.rs:401` builds `base.tar.zst` (`zstd -19` over 2.5 GB) outside `parts::system`; `parts.rs:493-496` includes `file_sha256("/proc/self/exe")` in overlay keys; `tools/reciso/src/lib.rs:248-266` `fs::copy`s 1.6 GB into `.reciso-*/iso-root/`; `target.rs:845-945` reads 2.5 GB twice per `write_tar`; `container.rs:318-325` writes+syncs `.container-layer.tmp` then re-reads it for `file_sha256`.
- **Downstream tax:** **~79 GB** ISO + **~45 GB** preflight re-hashing on every gate run even when cached; **53 read-only qcow2-overlay VMs** running 1-at-a-time on an 8-core host; **~19 GB** redundant ISO staging copy; **~30–90 s** wasted `cargo vendor`; **~2–4 min** overlay bust per `distro-builder` edit; multi-GB `.o` tar/ptrace waste in `linux.rhai` & `compiler.oci.tar`.
- **Architectural overhaul:** Run gate cells in-process (or with a disk-backed `(dev, ino, len, ctime)` digest cache) + DAG-schedule independent overlay/live/host cells across `--vm-jobs 2..3` (with unique per-cell libvirt domain names); hoist `fresh::require_current()` once; replace `recab_fact` tarball decompress with `rootfs-source/usr/bin/recab` check; fix `linux.rhai` (`O=` without `cp -RP`), `compiler.oci.tar` host staging, `tools.rs` `cargo vendor` memoization, Acorn `licence_files::harvest` lazy cache gate, `base.tar.zst` part cache, `/proc/self/exe` → overlay-source digest, `reciso` `hard_link`, and single-pass `write_tar`/`container.rs`.
- **Blast radius:** Contained to `xtask`, `testing/install-tests`, `distro/builder`, `tools/reciso`, `tools/recipe`. Preserves `zstd -19` owner decision cleanly.

---

### U7. `reclogin` Idle & Boot Architecture (100% CPU Paused Spin + 24/7 D-Bus/Polkit Polling + Full-Disk Boot Crawl)
- **Current assumption:**
  - `reclogin-greeter/watch.rs:184-205` + `main.rs:290-342`: `watch_due()` returns `self.watch.rescan_at` even when `self.paused == true` or `self.watch.asleep == true`, while `tick()` returns early when `paused` without advancing `rescan_at`!
  - `reclogind/loginhelper.rs:68, 275-334, 497-533` already runs a D-Bus signal watch thread, yet STILL polls `REREAD = 5s` (720×/hr × 5+ synchronous `ListSessions`/`GetAll`/`CanSuspend`/`CanReboot`/`CanPowerOff` polkit calls across 3 processes) even when `greeter_away == true`. `login.rs:83, 291, 864` polls `DESKTOP_LOOK_MS = 5000` (720×/hr) even though `Group.leader` (`session.rs:493`) **already holds a `pidfd`**.
  - `reclogind/main.rs:302` + `guest.rs:389, 981-1013, 1975-2024` unconditionally runs `strip_setid_everywhere()` over every writable non-`nosuid` FS (`/var` + `/home` bind mount) on **every boot** even when `guest = off` (up to `SETID_BUDGET = 60s`, repeating in `schedule_retry()` every 60s→30min if >60s!). Guest logout runs cleanup **3×** (`guest.rs:33-36, 2557, 2590`) with double walks + ~14 `/proc/self/mountinfo` parses.
  - `4a87447` shipped 3× `2560×1440` PNGs (1.8–2.45 MiB, 14.75 MiB RGBA) decoded + CPU `FilterQuality::Bicubic`-scaled synchronously before first KMS frame (`paint/mod.rs:43-87, 139-180`), keeping both 14.75 MiB + screen pixmap in RAM.
- **Downstream tax:** **100% CPU core spin** whenever greeter is paused; 24/7 idle D-Bus/polkit/DRM wakeups preventing CPU C-states; up to **60 s full-disk `/var`+`/home` crawl** at boot; ~80–250 ms *(est.)* + 14.75 MiB extra RAM at greeter startup.
- **Architectural overhaul:** Return `None` from `watch_due()` when `paused || asleep` (keep active `PING_EVERY = 3s`/`RESCAN_EVERY = 3s` intact per owner decision); pause `loginhelper` `REREAD` while `greeter_away == true`; add `Group.leader` `pidfd` directly to `reclogind`'s `pollfd` array (0 wakeups/hr); gate `strip_setid_everywhere` behind a `guest-dirty` persistent flag (written+fsynced before guest login, cleared after clean sweep — or mount `/home` `nosuid`), dropping boot crawl from `O(all_inodes) → O(1)` when Guest is unused; coalesce guest logout cleanup to 1 pass + 1 `mount_points()` snapshot; switch greeter background to `Bilinear`, drop `self.art` after scale, and consider 1080p/lower-cost decode assets.
- **Blast radius:** Confined to `tools/reclogin` (and optional `/home` `nosuid`). Preserves all guest setid security invariants and active greeter liveness budgets.

---

### U8. `tools/recweb` & `tools/gui` Subprocess Storms, Overview Python `firewall-cmd` Cascade & HTTP `Connection: close`
- **Current assumption:**
  - `tools/recweb` runs stateless CLI subprocesses per HTTP click with zero server/client caching: sign-in on `#/installed` fires **11 `recipe` procs (5 exact duplicates)** (`app.js:369-371, 684, 1164`, `installed.js:43-48`, `words.js:271-290`), every tab runs 3 serial waves (6–7 `recipe` procs, ignoring `history` most of the time). `ops/system.rs:964-1169` (`network.read`) serially spawns `2 + 2Z + S` **Python `firewall-cmd` processes**, and `web/pages/overview.js:278-286` calls `network.read` solely to extract 1 IP address (`~1.5–4 s` *est.* wasted per Overview load!). `services.list` (`ops/system.rs:530-678`) cascades `list-units` + `list-unit-files` + `list-sockets` + `ss` + `ceil(unloaded/100)` `systemctl show` calls.
  - `tools/recweb/src/server/mod.rs:535-610` + `http.rs:315-316` enforces HTTP/1.1 `Connection: close` + `no-cache` + uncompressed 1.1 MiB embedded assets (`assets.rs`) → **25–40 TCP+TLS handshakes + threads** per load, plus 5 s `pollRuns` (720 handshakes/hr) + 15 s `heartbeat` (even when `document.hidden`) + 4 s `logs` `journalctl` poll (even when hidden, omitting `{ auto: true }` so it silently defeats the 15-min admin idle timer!) + 5 s OS thread spawn per session (`mod.rs:633`) + 2ms/50ms `SO_RCVTIMEO` terminal busy-poll (`sockets.rs:119-129`) + 20ms `try_wait` poll (`ops.rs:1489`).
  - `tools/gui/recipe`: even after `ed4abb0`, hard 8-query barrier (`client.cpp:449`) blocks Browse paint behind `recipe storage --json` (`state.rs:461-550` full tree walk) + `--system updates` (`recab status` spawn), re-runs all 8 on `WindowActivate` after 20 s (`window.cpp:98`), and rebuilds every row + linear scans per keystroke with zero debounce (`window.cpp:73`, `pages.cpp:444-555`, `model.cpp:268-479`). `tools/gui/disk` (Recdirstat, `PERF-DSK-01`) runs an eager 1-thread walk on open + synchronous UI-thread `findMess()`, `composition()`, and recursive `Node::newest()` (`scan.cpp:129-135`, `pages.cpp:250`, `browse.cpp:481`).
- **Architectural overhaul:**
  1. Add a shared **`recipe snapshot --json`** subcommand (1 process, 1 catalog parse, 1 `recab status`, opt-in `--include-storage`) used by both `recweb` and `tools/gui/recipe`.
  2. Split `network.links` (zero-spawn `libc::getifaddrs` already in `tls.rs:265-299`) for `overview.js`, and replace `2 + 2Z + S` `firewall-cmd` calls with `--list-all-zones` + `/usr/lib/firewalld/services/*.xml`.
  3. Add HTTP/1.1 keep-alive + `ETag`/`304` + pre-gzipped assets + single SSE `/api/events` (folding `pollRuns`/`heartbeat`/`logs`) + `pidfd_open` + `poll()` terminal I/O in `recweb`.
  4. In `tools/gui`: decouple Storage/History from Browse first-paint; `stat` marker files before `WindowActivate` reload; debounce + index Recipe Browse search; compute `Node::lastUsed` bottom-up + `findMess`/`composition` off-thread under `IOPRIO_CLASS_IDLE` in Recdirstat.
- **Blast radius:** Contained in `tools/recweb`, `tools/gui`, and one additive subcommand in `tools/recipe`. Preserves `SLOW = 4s`, `ADMIN_IDLE = 15 min`, and `kit/run.cpp` reentrancy.

---

### U9. `PackageStore` `O(total_store_files)` Generation Copying + Per-Dir `fsync()` Storm + Triple-Hash Inputs + `O(V²)` Rhai
- **Current assumption:**
  - `PackageStore` (`tools/recipe/src/packages.rs:796-823, 899-1193`) rebuilds every untouched installed package inside every new generation `g-N/` via symlink checks, `openat2`, `hard_link`, and post-check — then loops over **every directory in the entire generation** calling **`File::open(entry.path())?.sync_all()?`** (`:1142-1150`) instead of `fsx::sync_new_directories` (512-fd batching)!
  - `inputs/{discover.rs,mod.rs,root.rs}` serially hashes every input file **3×** (before `(dev, ino)` dedup in `discover.rs:508-522`, again in `prepare_invocation`, and a 3rd time to `io::sink()` in `stage_inputs`), computes discarded SHA-256s in `Archive::file`, and round-trips `seed_target` through `restore.tar` (`host.rs:217-224`).
  - `needs::declarations` (`needs.rs:777-788`) compiles Rhai ASTs before checking `done` (`O(V²)`), `execution::eligibility` (`execution.rs:138-179`) compiles recipe/base 3–4×, and `ginux validate` spawns twice per node (`backend.rs:160`, `inputs/mod.rs:157`).
- **Downstream tax:** Installing 1 tiny user CLI on a 50-pkg / 4,000-dir user store runs ~250k syscalls + **4,000 serial synchronous dir `fsync` commits** (`O(N²)` on sequential installs); 500 MB dependency trees pay 1.5–2.5 GB serial SHA-256 + staging copies before worker launch; 15-node graphs pay 100–200 redundant Rhai compilations.
- **Architectural overhaul:** Store immutable per-package trees under `store/packages/<name>-<digest>/` so generations hold only profile symlinks + `receipt.json` (`O(changed_package)`, and use `fsx::sync_new_directories` immediately at `packages.rs:1142-1150`); single-pass `(dev, ino)`-deduped parallel input staging; per-command Rhai `DeclarationCache` + single `ginux validate`.
- **Blast radius:** Internal to `tools/recipe`.

---

### U10. Boot Architecture: Monolithic Initramfs (14.3–15.2 MiB Dead) + Double Mount + Shared GZIP `NO_HZ_FULL` Kernel + Coupled Services & Coldplug
- **Current assumption:**
  - `initramfs-installed.img` ships all 11 `MODULE_METADATA_FILES` (**2.10–2.17 MiB** never read by busybox init, `recinit/src/modules.rs:253-258`), all ~583–637 compiled `.bmap` keymaps (**12.12 MiB** uncompressed, `install.rs:328-377`), and both Intel+AMD uncompressed microcode (`microcode.rs:64-67`, 2× on ESP, 3× on live UKIs); `init_installed.template:243-250, 349-380` `insmod`s 9 LUKS keyboard drivers on plain boots and mounts/unmounts/remounts root twice in `repair_modes` (evicting ext4 cache).
  - `distro/variants/_shared/kconfig` uses single-core slow `CONFIG_KERNEL_GZIP=y` (20–21 MiB) + uncompressed `.ko` modules (**149–161 MiB** per root = **300–322 MiB** across A/B) + `CONFIG_NO_HZ_FULL=y` (context-tracking overhead on every syscall/IRQ when `nohz_full=` is never used) + `CONFIG_MD_AUTODETECT=y` + desktop defaults shared with headless EmberOS.
  - `tools/recipe/src/helpers/tree.rs:114-136` (`enable_service`) couples eager `multi-user.target.wants` with D-Bus `Alias=` symlinks (`cups`/`avahi`/`bluetooth`, preventing `PERF-BOOT-06`); `installed-system.rhai:528` runs bare `udevadm settle` on encrypted disks (`:51, 85` on all AcornOS + `rc_parallel="NO"`); `recipes/audio.rhai:88` polls `while kill -0; do sleep 1; done` (**3,600 forks/hr** on AcornOS); `recab-started` walks **31k–90k entries** of the other root on every A/B boot (`ab.rs:864`); `recboot-refresh` scans UEFI `Boot####` EFIVARs twice (`loader.rs:428, 478`).
- **Architectural overhaul:** Delete `MODULE_METADATA_FILES` copy; lazy-load keyboard `.ko`s inside `open_luks prompt`; fix `repair_modes` single mount (`BLKROSET` on ro bdev or single check); append per-machine tiny `(vendor microcode + active keymap)` cpio segment at `recinit`/`recab` install time; switch kernel to `CONFIG_KERNEL_ZSTD` (or `LZ4`) + `CONFIG_NO_HZ_IDLE` + `CONFIG_MODULE_COMPRESS_ZSTD` (systemd) + Ember server kconfig split; add `enable_dbus_alias` in `tree.rs`; use `udevadm trigger --settle --subsystem-match=block --sysname-match="dm-*"`; set Acorn `rc_parallel="YES"` and FIFO wait in `audio.rhai`; skip/cache `recab-started` other-root fingerprint unless superblock/receipt changed; snapshot EFIVARs once in `recboot`.
- **Blast radius:** `recinit`/`recboot`/`recab` and `tree.rs`/`recipes` changes work immediately without kernel rebuild; kconfig changes take effect on next owner-authorized kernel build (`AGENTS.md` rule).

---

## §3. End-to-End Pass & Barrier Ledgers

### Fresh Install (`LevitateOS` Desktop — 32 Default Recipes, *est.* 1.8 GB Desktop / 4.3 GB Root A)
| Mode | Disk Writes | Disk Reads | Zero Read-Back | SHA-256 Hashed | `syncfs` | `fsync`/`sync_dir` | Argon2id (runs / bench) |
|---|---:|---:|---:|---:|---:|---:|---|
| **A/B Encrypted** | **~12.8 GB** *(est., 3.0× final root)* | **~25.0 GB** *(est.)* | **~4.3 GB** *(est.)* | **~14.8 GB** *(est.)* | **≥69** | **≥235** | **15 runs / 6 bench (~30–42 s *est.*)** |
| **A/B Plain** | **~12.8 GB** *(est.)* | **~25.0 GB** *(est.)* | **~4.3 GB** *(est.)* | **~14.8 GB** *(est.)* | **≥69** | **≥235** | 0 |
| **Mutable Plain** | **~5.9 GB** *(est.)* | **~10.2 GB** *(est.)* | 0 | **~6.0 GB** *(est.)* | **≥66** | **≥205** | 0 *(Encrypted: 4 / 2, ~8–12 s est.)* |

### OS Release Update (`N → N+1`: 25 MB Base Delta in 888.5 MB / 2.50 GB Base + `boot.tar.zst` 25 MB + `G=12` Groups)
| Mode | Downloaded | Decompressed | Persistent Writes (+ Doomed Staging) | SHA-256 Hashed | `syncfs` Barriers | `fsync` / `sync_dir` | Extra Metadata Walks |
|---|---:|---:|---:|---:|---:|---|---|
| **Mutable (`recupdate`)** | **925 MB** (+ groups) | **2.525 GB** (+ groups) | **~3.48 GB** (**139×** delta; incl. 2.475 GB doomed `syncfs` flush) | **~6.90 GB** (**276×** delta) | **`4 + 2G` = 28×** | **~65+ / ~45+** | 0 |
| **A/B (`recab update`)** | **925 MB** (+ groups) | **2.55 GB** (+ groups) | **~3.53 GB** (+ 2× group cross-`/var` copy + 25 MB throwaway ESP) | **~14.40 GB** base / **~19–22 GB** desktop | **`5–6 + 2G` = 29–30×** (+ `/var` per seed) | **~75+ / ~55+** | **5–6× `fingerprint()`** (~157k–480k `fstatat`) |

### Recipe & Build/Gate Key Amplification Ratios
- **Host default `recipe install` (`~1.5 GB` group, `persist_state=true, keep=false`):** 3 GB `export.tar` write + 3 GB re-read SHA-256 (`retained.rs:519`) + 3 GB `fsync()` + 1.5 GB unpack (instead of ~1 ms `rename()`).
- **Ginux active build supervision:** **~45 host process forks/sec** (`awk`/`cat`/`sleep` polling = ~27,000 forks per 10-min build) + **6 ptrace stops & 2× `mmap_lock`** per path syscall.
- **Release Gate (`101` cells, `testing/gate.toml`):** **45× 1.75 GB ≈ ~79 GB** serial 8 KiB ISO re-hashing + **~45 GB** preflight re-hashing even when 100% cached; **1 VM at a time** across 3 distros (53 cells are RO qcow2 overlays); **~19 GB** `reciso` staging copies across 12 ISOs; **~31×** `cargo vendor --offline`.

---

## §4. Complete 2026-12-13 (`PERF-*`) Status Ledger at HEAD (2026-12-18)

### Area 1 — Boot & Idle
| ID | Dec 13 Finding | Status at HEAD | Evidence / What Changed |
|---|---|---|---|
| `PERF-BOOT-01` | `timeout 5` boot menu | **Owner-decided (keep 5 s)** | `tools/recab/src/entry.rs:400`, `recupdate/src/boot.rs:161`, `reciso/src/lib.rs:337`. Do not change. |
| `PERF-BOOT-02` | `modules.*` metadata in initramfs | **OPEN (worse scope)** | `recinit/src/modules.rs:253-258`: **2.10–2.17 MiB** dead; `44f1f74` added 9 keyboard `.ko`s so non-empty guard fails; init never reads `modules.*`. |
| `PERF-BOOT-03` | Dual-vendor uncompressed ucode | **Partly hardened; size open** | `recinit` `338d8d3`/`ef592b1` hardened; Ember ucode wired (`609e725`); still concatenates both vendors uncompressed (`microcode.rs:64-67`). |
| `PERF-BOOT-04` | LUKS Argon2id params + 1 s poll | **OPEN (security call) + poll** | `recpart/src/exec.rs:437-462` (`1 GiB / 4 / 2000 ms`); `init_installed.template:106` polls unlock with `sleep 1`. |
| `PERF-BOOT-05` | Maximal `=y` kernel + GZIP | **OPEN (now shared w/ server)** | `distro/variants/_shared/kconfig`: 559 `=y`/310 `=m`, GZIP, `NO_HZ_FULL`, uncompressed `.ko` (149–161 MiB), shared w/ EmberOS. |
| `PERF-BOOT-06` | CUPS/Avahi/BT eager at boot | **OPEN (reverted same day)** | `recipes` `8adad27` reverted `a571165`; `tree.rs:114-136` couples unit enable & D-Bus `Alias=`; `cups.path` & `mpris-proxy` + OpenRC still eager. |
| `PERF-BOOT-07` | `udevadm settle` in `dm-change` | **Fixed plain systemd; OPEN encrypted & AcornOS** | `installed-system.rhai:528` still runs bare `udevadm settle` when `/sys/block/dm-*` exists; `:51, 85` enables `udev-settle` unconditionally on AcornOS. |
| `PERF-BOOT-08` | `1 s` sleep + full `blkid`/`findfs` | **OPEN** | `init_tiny.template:79-90`, `init_installed.template:106, 269-288, 392-399`. |
| `PERF-BOOT-09` | Unbounded root/`/var` `e2fsck` | **OPEN** | `init_installed.template:312, 416` (`other-root` `:833` has `timeout -k 5 60`). |
| `PERF-BOOT-10` | All ~600 keymaps in initramfs | **OPEN (~4× Dec 13 figure)** | `recinit/src/install.rs:328-377`: measured **12.12 MiB** uncompressed binary `.bmap` unpacked on every boot. |
| `PERF-BOOT-11` | `quiet loglevel=3` installed entries | **FIXED** | `recab/src/entry.rs:23, 210-221, 316` (`aefb8a8`/`ce4ed7f`). |

### Area 2 — Install Path
| ID | Dec 13 Finding | Status at HEAD | Evidence / What Changed |
|---|---|---|---|
| `PERF-INST-01` | `recab` triple pass + serial hash | **Partly fixed; core OPEN** | `recab` `aefb8a8`/`8f88960`/`a4f0fda` added ≤4-worker static capture & hardlink dedup; 3 passes, single-thread read-back copy & 2 MiB/file alloc remain. |
| `PERF-INST-02` | Serial `cp -aT` + `count()` walk | **OPEN** | `tools/recstrap/src/bin/recstrap/rootfs.rs:33, 52-61, 123-147`. |
| `PERF-INST-03` | Desktop bytes written 3× (4–5× A/B) | **OPEN (reflink N/A on ext4)** | Cross-FS `STATE→ROOT_A` (`recsetup/plan.rs:300` + `journal.rs:1338`) + `ROOT_A→ROOT_B`. Move scratch to `ROOT_A` + batch txns. |
| `PERF-INST-04` | Base/parts read ~4× on fetch | **Partly fixed** | `recupdate` `f4794a1`/`b5f9e94`/`7805277` fixed HTTP pool + tee-hash; `parts.rs` serial 8 KiB unpack + `from_cache` re-copy/re-read remain. |
| `PERF-INST-05` | Sequential LUKS Argon2id | **OPEN (15 runs / 6 bench)** | `recpart/src/exec.rs:418-489, 763-790`: `luksAddKey`/`open` unlock slot 0 instead of slot 2/`--volume-key-file`; serial across partitions. |
| `PERF-INST-06` | `recab` `5×d` `openat` + xattr/alias scans | **OPEN** | `filesystem.rs:30-74`, `sync.rs:598-610, 706-731`, `filesystem.rs:412`. |
| `PERF-INST-07` | Root-effects slow Ginux copy | **FIXED (15m39s → 6–12s)** | `recipe` `212c388` native host `RootView` (`host/root_view.rs`); minor `root-effects.rhai:312-324` shell walk on fresh install. |
| `PERF-INST-08` | Serial `mkfs` + 250 ms polls | **OPEN** | `recpart/src/exec.rs:162, 722, 879` (serial synchronous `BLKDISCARD` too). |
| `PERF-INST-09` | Chroot spawns + *new `recsetup` findings* | **No action chroots; OPEN `recsetup`** | `recsetup` `fs::read`s 220 MB `locale-archive` + walks 600+ TZif + 637 keymaps on every `inspect`/`plan`/`apply` + ~32 `apply.json` `fsync`s. |
| `PERF-INST-10` | TUI plan rebuilds + *64-way `faultAt()`* | **OPEN (worse than noted)** | `system-setup/use-setup.ts:97-114` spawns up to 64 concurrent `recsetup plan`; `disk-plan` omits `--inventory`; `apply` lacks live NDJSON streaming. |

### Area 3 — Update Path
| ID | Dec 13 Finding | Status at HEAD | Evidence / What Changed |
|---|---|---|---|
| `PERF-UPD-01` | `recab` 3× full capture | **Partly fixed; core OPEN** | Capture hashed by ≤4 workers (`inventory.rs:102-171`), still 3 full passes (7.5–15 GB); no metadata quick-check or hash-while-write verify skip. |
| `PERF-UPD-02` | Monolithic 888.5 MB `base.tar.zst` | **OPEN (XL, 1.1+ wire gated)** | `1.0` readers require monolithic `base`; `1.0 → 1.1` keeps `base`, optional `base_segments` unlocks `1.1 → 1.2+` delta wire fetch. |
| `PERF-UPD-03` | Reconcile stages/dresses all base files | **Partly fixed; 2.475 GB flush OPEN** | `recipe 2b99a12` marks `file`/`symlink` `untouched`; `unpack_base` still writes 2.50 GB + `syncfs` flushes 2.475 GB before `discard`; dirs not `untouched`; `change.json` ~15 MB. |
| `PERF-UPD-04` | Serial staging hash + adopt/observe overlap | **Mostly fixed** | `2b99a12` + `228f2e3` parallelized staging & added `DirCache`; `adopt_written` + `observe` overlap (`system.rs:1948-1950`) and base re-hash remain. |
| `PERF-UPD-05` | A/B copy overwrites + throwaway ESP | **OPEN** | `recab/src/update.rs:789-816`; `ab.rs:496-507` also does throwaway 25 MB ESP copy + 12 syncs deleted at `update.rs:795-798`. |
| `PERF-UPD-06` | `2× syncfs` per txn × base/groups/effects | **OPEN (`4 + 2G` `syncfs`)** | `release_route.rs:557-593`, `journal.rs:1432, 1699` (28–30× `syncfs` for `G=12`). |
| `PERF-UPD-07` | Serial 3-archive fetch + fresh TLS + re-hash | **Partly fixed** | `recupdate` TLS pool + tee-hash fixed; `recipe` `release::verify` re-hashes 900 MB + `boot::unpack` re-hashes 25 MB. |
| `PERF-UPD-08` | Syscall × in captures | **FIXED `recipe`; OPEN `recab`** | Fixed in `recipe` (`228f2e3` `DirCache`); still open in `recab` (`Root::entry`, `capacity()`, `safe_aliases()`). |
| `PERF-UPD-09` | Hardlink double-hashing in `recab` | **FIXED** | `recab` `a4f0fda` + `aefb8a8` (`inventory.rs:103-116` dedupes by `(dev, ino)`). |
| `PERF-UPD-10` | ~6 metadata `fingerprint` walks / update | **OPEN** | Exact HEAD count: 5–6 walks (`other_record.rs:191, 364, 510`, `update.rs:839`, `proven.rs:286`). |
| `PERF-UPD-11` | GUI `Run::lines` `remove(0, ...)` | **Owner-reverted for reentrancy — PRESERVE** | `tools/gui/kit/run.cpp:227-232` intentionally removes line before `emit` so reentrant dialog event loops do not re-emit. Do not change. |
| `PERF-UPD-12` | Offline `recupdate notice` connect stalls | **Partly fixed; blackhole open** | `e82d4b4`/`check = off` fixed offline `SUPPORT_END`; `net.rs:18` keeps `30 s` connect timeout (60–120 s on blackholed host). |

### Area 4 — Recipe & Ginux Execution
| ID | Dec 13 Finding | Status at HEAD | Evidence / What Changed |
|---|---|---|---|
| `PERF-REC-01` | Serial `fetch_pins` + unpooled `ureq` | **FIXED** (1 tiny residue) | `cb3b39d` → `2b99a12`: 8-worker parallel `fetch_pins` + thread-local `AGENT_POOL` (`scoped_response` unpooled). |
| `PERF-REC-02` | `30 s` connect + `[1,3,9]` retries | **Partly fixed (`retry` reverted)** | `15 s` connect (`net.rs:29`); `fb998b9` restored 4 attempts `[1,3,9]` (`retry.rs:32-34`). |
| `PERF-REC-03` | Per-invocation Ginux lifecycle tax | **Partly improved; core OPEN** | Direct helper when root (`652bc60e`) + host `RootView` (`212c388`); 2,508-line bash helper, `mkfs.ext4`, `prune`, `script(1)`, 45 forks/sec remain. |
| `PERF-REC-04` | `vcpus = jobs` + Mode 3 ptrace wall | **Stability fixed; Mode 3 OPEN** | `ginux@223de663` fixed `clone3`/SMP & `vcpus` absent from `contract_digest`; 6-stop `mmap`/`munmap` + exit stops open (U1). |
| `PERF-REC-05` | Repeated hashing across pipeline | **Mostly fixed; 4 gaps remain** | `cb3b39d`/`2b99a12`/`228f2e3` fixed download/staging/tar; `Retained::commit`, `inputs/` (3×), `adopt+observe`, `from_cache` open. |
| `PERF-REC-06` | Per-download `sync_all` | **FIXED (as settled)** | `43d3762` removed pinned download `sync_all`; `fetch_response` metadata `sync_all` kept. |
| `PERF-REC-07` | Uncached DNS per invocation | **FIXED** | `cb3b39d` + `4f633bb` (`inputs/network.rs:342-399`, 60 s cache). |
| `PERF-REC-08` | `2× syncfs` per `system::apply` | **OPEN (`2K` per batch)** | `system.rs:2435-2445`, `journal.rs:1463-1493` (U2/U5/U9). |
| `PERF-REC-09` | Unconditional `ldconfig` + root effects | **FIXED** | `89d8b69` (`beyond_profile`), `212c388` (`RootView`), `2b99a12` (`Plan::affects_library_cache` + `LDCONFIG_DUE`). |
| `PERF-REC-10` | Multi-hop copies + `.payloads/` + `files.tar` | **OPEN (worse: hits host too)** | `!keep` installs set `retained = Some` disabling `can_move` (U2); `.payloads/` spills `/work` even with 0 tar hardlinks; `export.rs` duplicates hardlinks. |
| `PERF-REC-11` | 8 KiB download buffer | **FIXED downloads; residue in `extract`/`from_cache`** | `43d3762` (1 MiB downloads); `extract.rs` 8 KiB/unbuffered + `from_cache` 8 KiB remain. |
| `PERF-REC-12` | Fixed 25–100 ms polling loops | **Mostly fixed; Ginux 45 forks/s open** | `2b99a12` backoff in `ginux.rs`/`worker_io.rs`/`process.rs`; `system_route.rs:773` (20 ms), `packages.rs:468` (25 ms), helper 100/200 ms loops remain. |

### Area 5 — Build Pipeline & Gate
| ID | Dec 13 Finding | Status at HEAD | Evidence / What Changed |
|---|---|---|---|
| `PERF-BUILD-01` | Kernel `-j2` cap via `vcpus` | **OPEN — BOTH BLOCKERS GONE** | `pipeline/kernel.rs:250-259` still `.clamp(1, 2)` despite `ginux@223de663` & `ginux-contract` (`vcpus` unhashed). |
| `PERF-BUILD-02` | All non-kernel compiles `JOBS=1` | **OPEN** (except `core_utilities.rs`) | `tools.rs`, `release.rs`, `desktop_apps.rs`, `display_server.rs`, `login_screen.rs`, `container.rs` omit `.jobs(...)`. |
| `PERF-BUILD-03` | No ccache; kconfig wipes `kernel-build` | **OPEN** | `linux-compile.rhai:68-70`, `kernels/publish.rs:447`, `CARGO_INCREMENTAL=0`, plus `linux.rhai:67` `cp -RP kernel-build` in Ginux. |
| `PERF-BUILD-04` | Serial `write_tar` hashing | **Partly fixed (`228f2e3`)** | Parallel `hash_all` in `target.rs:389` landed; `write_tar` still reads 2.5 GB twice × twice per release (`filesystem.erofs` + `base.tar.zst`). |
| `PERF-BUILD-05` | Duplicate `system_inputs` digests | **Partly fixed (`b16f9c2`, `2e36530`)** | `layout_digest`/`tree_digest` memoized; `roots_digest`/`system_sources_digest`/tool binary `file_sha256`/3rd `check_kernel` unmemoized. |
| `PERF-BUILD-06` | Re-hashing immutable part outputs | **Partly fixed (`b16f9c2`)** | ≤4-worker static chunks + `(dev, ino)` dedup; 12× re-hash across 4 products × 3 distros + 8 KiB `release_manifest::verify` + `syncfs` in `finish()`. |
| `PERF-BUILD-07` | Dev profile unoptimized | **FIXED** | `Cargo.toml:63-82` (`opt-level = 3` for `sha2`, `distro-builder`, `levitate-recipe`, `recinit`, `reciso`, `recuki`). |
| `PERF-BUILD-08` | `check tui` ~23.8 min sleep floor | **FIXED** | `3453b01e`/`4f16ea94`/`872dbfe1`/`2c4f173c` (1 PTY/story + `LEVITATE_TUI_IDLE` + `TMPDIR`). Runs serially (parallelizable). |
| `PERF-BUILD-09` | Gate hashes ISOs 2×/cell (~300 GB) | **Partly fixed — broken across gate** | `install-tests` `MEMO` (`d9d901d`, `2b85b4e`) drops post-hash, but `gate.rs:1765-1793` spawns 101 subprocesses → **~79 GB + ~45 GB** 8 KiB re-hashing remains. |
| `PERF-BUILD-10` | Gate VMs & cells serial | **OPEN** | `gate.rs:1186-1274` strictly serial across 3 distros × 4 products × 101 cells (53 are RO qcow2 overlays). |
| `PERF-BUILD-11` | `xtask check` duplicate `check`/scripts | **FIXED** | `3453b01e` (`check.rs:41-73` clippy + `--skip-scripts` in `check tui`). |
| `PERF-BUILD-12` | `zstd -19` release archives | **OWNER-DECIDED (keep `-19`)** | `builder` `2e36530` keeps `-19`; orthogonal waste: `base.tar.zst` outside `parts::system` & serial after `reciso`. |
| `PERF-BUILD-13` | `mkfs.erofs`/UKIs/ISO staging copy | **Partly fixed** | Parallel UKIs fixed (`reciso` `05edcd3`, `6ef2997`); `erofs-utils 1.8.10` defaults `--workers=8`; `reciso` `fs::copy` of 1.6 GB/ISO STILL OPEN. |
| `PERF-BUILD-14` | `/proc/self/exe` overlay bust + licence | **Partly fixed** | Parallel `licence_files::digest` fixed (`b16f9c2`); `/proc/self/exe` overlay key (`parts.rs:493`) & pre-cache Acorn `licence_files::harvest` (`source.rs:180`) OPEN. |

### Area 6 — Desktop GUIs, Web Console & User Runtime
| ID | Dec 13 Finding | Status at HEAD | Evidence / What Changed |
|---|---|---|---|
| `PERF-DSK-01` | Recdirstat eager scan + UI post-process | **OPEN (worse than noted)** | `disk/src/window.cpp:167, 299-314`, `pages.cpp:250`, `browse.cpp:481`, `scan.cpp:129-170`: 1-thread walk + synchronous `findMess`/`composition`/recursive `Node::newest()`. |
| `PERF-DSK-02` | Recipe GUI 8-query startup & reload | **Partly improved (`ed4abb0`, `b7efc98`)** | Queries run in parallel (`b7efc98` fixed `query()` dangling ref); 8-query barrier (`storage`/`recab status`) & 20 s `WindowActivate` reload remain. |
| `PERF-DSK-03` | Greeter 3 s ping / 3 s DRM rescan | **OWNER-DECIDED + BUG** | `a2b4f28` kept 3 s/10 s active liveness (stops on session); **paused 100% CPU busy-loop bug** (`watch.rs:184-205`) & asleep DRM rescan found. |
| `PERF-DSK-04` | `reclogind` desktop check poll | **5 s poll despite `pidfd`** | `login.rs:83, 291` polls every `5000 ms` (`0f2ccb2`, 720×/hr) even though `Group.leader` holds a `pidfd`. |
| `PERF-DSK-05` | CUPS/Avahi/BT resident at boot | **OPEN (reverted)** | Same root cause as `PERF-BOOT-06`. |
| `PERF-DSK-06` | Session-start poll sleeps | **OPEN (bounded)** | `session.rs:722-782` (100 ms/50 ms), `display.rs:54-161` (1 s/200 ms), `guest.rs:1336, 2359` (20 ms). |
| `PERF-DSK-07` | ~551 MiB default desktop bundle | **Owner product decision** | No action. |
| `PERF-DSK-08` | Greeter PNG/font decode before frame | **OPEN (~2.4× larger)** | `4a87447`: 3× `2560×1440` PNGs (1.8–2.45 MiB → 14.75 MiB RGBA) + synchronous CPU `Bicubic` scale (`paint/mod.rs:167-178`). |

---

## §5. Surgical Local Fixes (Same-Day High-ROI Wins)

| Priority | Location (`file:line`) | Issue & Fix | Estimated Impact |
|---:|---|---|---|
| **1** | `tools/reclogin/src/bin/reclogin-greeter/{main.rs:290-342, watch.rs:184-237}` | **Live Bug:** Paused greeter spins `poll(..., 0)` at 100% CPU after 3 s; asleep display rescans DRM every 3 s. Return `None` from `watch_due()` when `paused \|\| asleep`, resetting `rescan_at` on wake/resume. | **Eliminates 100% 1-core CPU spin** & all DPMS-asleep wakeups. |
| **2** | `distro/builder/src/pipeline/kernel.rs:250-259`, `recipe/{mod.rs,tools.rs}`, `release.rs`, `desktop_apps.rs`, `display_server.rs`, `login_screen.rs`, `container.rs`, `xtask/src/tasks/kernels/publish.rs:475,526` | Both blockers (`clone3` + `contract_digest`) are gone: uncap kernel `.jobs` and set compile default to `available_parallelism().clamp(1, 16)`; set `publish.rs` to `(nproc-1).max(1)` + `XZ_OPT=-T0`. | **~4×–7× faster** *est.* cold kernel & prebuilt compiles on 8-core hosts. |
| **3** | `tools/recab/src/sync.rs:826-846` | Hoist `wanted`/`present` 1 MiB buffers out of per-file loop and skip `output.read_exact` (`memcmp`) when `detach \|\| m.is_none()`. | **−4.3 GB zero read-back** & **−100–180 GB heap churn** *(est.)* on fresh A/B install (~15 LOC). |
| **4** | `tools/recpart/src/exec.rs:450-489, 763-790` | Add `disk.key` (slot 2) immediately / use `--volume-key-file`, and pass `--key-slot 2` to `luksAddKey(recovery)` + `cryptsetup open`. | **−6 to −9 Argon2id runs (~12–18 s *est.*)** on encrypted A/B with identical LUKS2 security. |
| **5** | `tools/recipe/src/bin/recipe/release_route.rs:291-372` | Unlink `untouched` paths from `.recipe-apply-release/` *before* `system::apply`'s `syncfs` (interim before in-stream skip); mark unchanged dirs `untouched` (`system.rs:907-916`); omit `untouched` keys from `change.json` (`journal.rs:1146`). | **Eliminates 2.475 GB doomed disk flush** + 3–4k dir `dress()` + ~99% `change.json` shrink on updates. |
| **6** | `tools/recweb/{web/pages/overview.js:278-286, web/app.js:369-371,728-746, web/pages/logs.js:212-251, src/server/mod.rs:633-637}` | Split `network.links` (`tls.rs` `getifaddrs`) from `network.read` so Overview skips 9–15+ serial Python `firewall-cmd` procs; drop duplicate post-signin `api.hello()`; gate `heartbeat` & `logs` on `!document.hidden` + `{ auto: true }` on logs; stop 5 s thread spawn in `housekeeping`. | **−1.5–4 s *est.*** on Overview load + eliminates idle background polling & broken admin idle expiry. |
| **7** | `tools/tui/apps/install/{system-setup/src/presentation/use-setup.ts:97-114, disk-plan/src/presentation/disk-plan-screen.tsx:222}`, `tools/recstrap/src/bin/recsetup/{target.rs:357-414, plan.rs:390-417}` | Stop `faultAt()`'s 64-way `recsetup plan` storm; pass `--inventory` in `disk-plan`; replace `fs::read` of 220 MB `locale-archive` with header/table seek or `mmap`; validate single TZ/keymap without full tree walks; add `--choices services` for `boot-setup`. | Eliminates 64× `recipe` spawns + 220 MB RAM churn per `inspect`/`plan`/`apply`. |
| **8** | `tools/recab/src/{ab.rs:496-507, update.rs:789-798, 839, other_record.rs:190-199, proven.rs:283-296}` | Skip throwaway `esp.copy_slot` + `runtime::apply_to_other` inside `copy_locked` when called from `recab update`; suppress duplicate `WriteMarks::other-written` & pass fingerprint to `proven::check_other`. | **−25 MB ESP write + −12 FAT32 syncs** + **4 fewer full-root fingerprint walks** per A/B update. |
| **9** | `tools/recipe/src/helpers/build/extract.rs:64-97, 166, 245, 267, 426, 459`, `target.rs:783-795` | Cache verified ancestor dirs in `ensure_no_symlink_components` & `merge_tree` (eliminates ~680k `lstat`s / Mode 3 ptrace traps on a kernel tarball!); raise 8 KiB `BufReader` to 512 KiB–1 MiB & buffer `extract_deb`. | Huge speedup inside Ginux tarball extracts (680k → ~few k `lstat`s). |
| **10** | `tools/recipe/src/packages.rs:1142-1150` | Replace per-dir `File::open()?.sync_all()?` loop across the whole generation with `crate::fsx::sync_new_directories`. | **~512× fewer `fsync` barriers** on user `install`/`update`/`remove` even before U9. |
| **11** | `tools/recinit/src/{modules.rs:253-258, install.rs}`, `templates/init_installed.template:243-250, 312, 349-380, 416`, `installed-system.rhai:528` | Drop unread `MODULE_METADATA_FILES` (**−2.10–2.17 MiB**); `insmod` 9 LUKS keyboards lazily on prompt; remove `repair_modes` double root mount; bound root/`/var` `e2fsck` at 60 s; change `dm-change` to `udevadm trigger --settle --subsystem-match=block --sysname-match="dm-*"`. | Smaller/faster boot on all distros & unblocks `sysinit.target` on encrypted disks. |
| **12** | `tools/reclogin/src/bin/reclogind/{login.rs:83, 291, loginhelper.rs:68, 275-334, guest.rs:981-1013, main.rs:302}`, `paint/mod.rs:167-178` | Poll `Group.leader` `pidfd` instead of 5 s timer; pause `loginhelper` 5 s polkit RPCs when `greeter_away`; gate boot `strip_setid_everywhere` on `guest-dirty` flag; scale greeter background with `Bilinear` + drop raw `self.art` (`−14.75 MiB`). | Eliminates idle wakeups, 24/7 polkit churn, and boot `/var`+`/home` crawl when Guest is off. |
| **13** | `recipes/audio.rhai:88`, `installed-system.rhai:139-152, 585-587` | Replace AcornOS `while kill -0 ...; do sleep 1; done` with blocking pipe/FIFO wait (**−3,600 forks/hr**); drop eager `getty@tty2..6` links when autologin is unset. | Cleaner laptops/Acorn sessions + 5 fewer resident `agetty`s. |
| **14** | `tools/reciso/src/lib.rs:248-266`, `xtask/src/tasks/gate.rs:1204, 1542-1574, 1860`, `tui/check.rs:80-141` | `fs::hard_link` EROFS into `.reciso-*/iso-root/` (**−19 GB** across 12 ISOs); hoist `require_current()`, drop `base.tar.zst` scan in `recab_fact`, share `(dev, ino)` memo; parallelize `check tui`'s 26 renders / 51 stories / 18 snapshots. | Cuts ISO copy I/O, ~1–2 min serial gate overhead, and **~4–5×** `check tui` wall-time *(est.)*. |
| **15** | `tools/recshuttle/src/lib.rs`, `tools/recqemu/src/libvirt.rs:289`, `tools/recboot/src/loader.rs:428, 478`, `tools/gui/{recipe/src/{window.cpp:73, model.cpp}, disk/src/scan.cpp:129}` | Add SSH `ControlMaster=auto` in `recshuttle`; batch `virsh send-key` in `recqemu`; single `Boot####` EFIVAR snapshot in `recboot`; debounce/hash-index Recipe Browse + bottom-up `Node::lastUsed` in Recdirstat. | Faster VM scenarios, bare-metal boot, and responsive desktop GUIs. |

---

## §6. Already Well-Chosen / Owner-Decided (Do Not Regress)

- **Explicit owner decisions:** `timeout 5` boot menu (`recab/src/entry.rs:400`, `recupdate/src/boot.rs:161`, `reciso/src/lib.rs:337`); `zstd -T0 -19` release archives (`update_release.rs:535`, `default_set.rs:317`); `reclogin` `PING_EVERY = 3s` / `PONG_WITHIN = 10s` & active `RESCAN_EVERY = 3s` (`a2b4f28`); `tools/gui/kit/run.cpp:227-232` remove-before-emit (`PERF-UPD-11` dialog reentrancy); `tools/recweb` `SLOW = 4s` signin floor & `ADMIN_IDLE = 15 min` (`02e4d34`); `PERF-DSK-07` default desktop bundle (~551 MiB); `retry.rs` 4 attempts `[1,3,9]` (`fb998b9`) with 15 s connect & instant `404`→mirror failover.
- **Solid systems architecture to preserve & extend:**
  - `tools/recipe`: host execution & `RootView` native mount namespace (`212c388`), coarse per-phase `syncfs` (no per-file `fsync` on bulk paths), `RECIPE_EPHEMERAL_OUTPUTS=1`, `fsx::sync_new_directories` 512-fd batching, `O_TMPFILE` / `openat2` confinement, `target::hash_all` (≤16 threads, 1 MiB, hardlink dedup), `unpack_phase_parallel` + hardlink replay, `DirCache`, parallel `fetch_pins`, thread-local `ureq::Agent`s, 60 s DNS cache, compact front-coded `system.json` v2 (12.1 MB → 5.5 MB).
  - `tools/recab` & `tools/recupdate` & `tools/recstrap`: `recab` hardlink inode dedup (`a4f0fda`), `EXCLUDED` trees, 1 MiB range-diff writes + sparse `FALLOC_FL_PUNCH_HOLE`, `--key-slot 2` pbkdf2-1000 runtime & `--key-slot` `/var` unlock; `recupdate` `OnceLock<ureq::Agent>` + tee-hash + Range resume + `check = off` zero-network path; `recstrap` O(1) post-extract verify.
  - `tools/recguest`, desktop & build: `recguest` blocking virtio-serial agent (0 idle threads/timers); `reciso` parallel UKIs (`05edcd3`); `mkfs.erofs --tar=f` zstd-6 1 MiB chunks (`erofs-utils 1.8.10` `--workers=8`); `distro/builder` `flock`/hardlink/6-worker byte-sharded RPM unpack; `check tui` single-PTY event-driven `LEVITATE_TUI_IDLE` + `TMPDIR`; `install-tests` `overlay_install` qcow2 CoW overlays; `quiet loglevel=3` default vs `-safe.conf`; Baloo indexing off; PipeWire systemd socket activation; `recweb.socket` activation; `zram` zstd swap + weekly `fstrim.timer`; kernel `CONFIG_LRU_GEN_ENABLED=y` / `schedutil` / `amd_pstate`.

---

## §7. Recommended Landing Order & Measurement Plan

*(Per `AGENTS.md`, write and commit planned code first across waves, then verify everything together on the next owner-authorized build/gate run — never trigger intermediate rebuilds or CI waits between edits.)*

1. **Wave A — Live Bugs & Zero-Risk Multipliers:**
   - `reclogin` paused-greeter 100% CPU spin, `loginhelper` pause, `pidfd` session watch, `guest-dirty` boot crawl gate, `Bilinear` greeter scale (`U7`).
   - `recpart` slot-2 unlock order (`−12–18 s` *est.* encrypted install) + `recab` skip zero-read-back & buffer hoist (`−4.3 GB` reads).
   - `recweb` `network.links` for Overview, duplicate `hello` removal, hidden-tab gating, `logs` `{ auto: true }` (`U8`).
   - `distro/builder` uncap `.jobs` (`U1` partial) & `recipe/extract.rs` ancestor cache (`680k → ~few k` `lstat`s in Ginux) & `packages.rs` `sync_new_directories`.
2. **Wave B — Recipe / Install / Update Pass Elimination (`2–4×` End-to-End Speedup):**
   - `recipe` `!keep` skips monolithic `files.tar` → unlocks `can_move` (`U2`), plus batched multi-recipe `system::apply` + `adopt`/`observe` merge (`U2`/`U3`/`U5`).
   - `recipe` receipt-guided in-stream `unpack_base` + dir `untouched` + slim `change.json`, `recab update` skip throwaway ESP + redundant `fingerprint()` walks, `recsetup` `ROOT_A` scratch + `locale-archive` seek/`mmap` (`U3`/`U5`).
   - `recab` dirfd-stack walker + fresh parallel stream copy + hash-while-write verify elimination (`U4`).
3. **Wave C — Upstream Ginux & Build/Gate Overhaul (`U1`, `U2`, `U6`, `U8`):**
   - Upstream PRs to `gmkurtzer/ginux` (`tools/ginux`): persistent per-slot `native_path` page + `process_vm_readv` + Mode 3 `PTRACE_CONT` exit-skip + expanded `SECCOMP_RET_ALLOW`; native Rust lifecycle verbs & hardlink `export-tree`.
   - `distro/builder` & `xtask`: `linux.rhai` without `cp -RP kernel-build`, `compiler.oci.tar` host staging, `tools.rs` `cargo vendor` memoization, `base.tar.zst` part cache, `/proc/self/exe` → overlay source digest, `reciso` `hard_link`, `check tui` parallel stories, in-process/cached `gate` + bounded `--vm-jobs` DAG scheduler.
4. **Wave D — Boot Polish & `1.1 → 1.2+` Wire Delta (`U3`, `U10`):**
   - `recinit` metadata removal, lazy LUKS keyboards, single root mount, encrypted `udevadm trigger --settle`, Acorn OpenRC `rc_parallel="YES"` + FIFO audio wait, `tree.rs` `enable_dbus_alias`, kernel `ZSTD`/`NO_HZ_IDLE`/`MODULE_COMPRESS_ZSTD`, and `base_segments` + `base.manifest.zst` for `1.1 → 1.2+`.

### Measurement Checklist (On Next Owner-Authorized Build & Gate Run)
Record and compare before/after against the Dec 9 baseline:
- **Build & Gate:** Cold & incremental wall-time for `linux-compile`, `linux`, `tools`, `overlay`, `assemble`, `reciso`, `cargo xtask check tui`, and `cargo xtask gate run release` (noting `sys`/`user`/`wall` and peak RSS); verify `initramfs-installed.img` & `filesystem.erofs` sizes and `grep -c 'clone' /proc/...` absence of Ginux SMP errors at `jobs=8`.
- **Install (`test-install-base` / desktop AB encrypted):** Per-phase wall-time (`recpart`, `recstrap`, `fetch-parts`, `recipe install`, `root-effects`, `recab init`) and host block/page-cache I/O bytes.
- **Update (`recupdate apply` & `recab update`):** Wall-time split (`fetch`, `copy_locked`, `unpack_base`, `plan_base`, `apply base`, `groups`, `effects`, `boot`).
- **Boot & Desktop Idle:** `systemd-analyze` (`kernel` / `initrd` / `userspace` / `graphical.target`), Acorn OpenRC boot time, 60 s idle wakeups/sec + RSS of `reclogin*`/`recweb`/`systemd`/OpenRC, and time-to-first-paint of Recipe GUI & Overview in `recweb`.
