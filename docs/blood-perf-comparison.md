# Blood OS: 5-Tool Rewrite & Rust vs Blood Performance Comparison

Rewrite of the 5 simplest standalone CLI tools from `tools/` in **Blood `v0.0.25`** (`blood/`) with full CLI, protocol, cryptographic, and exit-code parity against the existing Rust release builds (`target/release/`), followed by end-to-end parity verification and performance benchmarking.

> **Important caveat (Blood v0.0.25 pre-alpha):** Blood's maintainers mark the compiler as early pre-alpha with unaudited cryptography (`std.crypto`) and known ownership-checker gaps. These Blood binaries live under `blood/` (compiled to `.artifacts/blood/`) for evaluation and benchmarking only — they do not replace the Rust tools shipped in LevitateOS/EmberOS/AcornOS releases.

## 1. Selected 5 Tools

| Tool | Rust source | Blood source | LOC (Rust → Blood) | Scope |
|---|---|---|---|---|
| `rec-power` | `tools/recboot/src/bin/rec_power.rs` | `blood/rec-power/` | 241 → 359 | OpenRC fast `poweroff`/`reboot`/`halt`/`shutdown` helper (`argv[0]` symlink dispatch via `/proc/self/cmdline`, `fork`/`setsid`/`flock`/`sync`/`reboot`) |
| `recguest` | `tools/recguest/src/main.rs` | `blood/recguest/` | 265 → 298 | QEMU guest agent (QMP JSON-RPC over Unix socket or virtio-serial, `0xFF` sentinel flush & delimited sync, 5-command allowlist) |
| `levitate-release-key` | `tools/release-key/src/main.rs` | `blood/release-key/` | 709 → 1,148 | Offline Ed25519 signer/verifier + full `age-encryption.org/v1` scrypt (`N=2^18`) + HKDF-SHA256 + HMAC-SHA256 + ChaCha20-Poly1305 STREAM, `prctl(PR_SET_DUMPABLE, 0)`, `/dev/tty` echo-off `termios` prompts, `getrandom` |
| `recfstab` | `tools/recstrap/src/{bin/recfstab,fstab,output,error}.rs` + `target-root` subset | `blood/recfstab/` | ~1,400 → 1,012 | `/proc/self/mountinfo` parser, `swapon`/`lsblk`/`blkid` + LUKS sysfs backing detection, ESP `umask=0077`, octal escape/unescape, `--write`/`--replace` durable atomic write, `E0NN` exit codes, JSON schema v1 |
| `reciso` (+ `recuki`) | `tools/reciso/src/*` + `tools/recuki/src/lib.rs` | `blood/reciso/` | 1,166 → 1,073 | Multi-UKI UEFI ISO builder (`ukify` via `std.tasks.par_map`, PE section reader, `systemd-sbsign`/`sbsign` signer, FAT16 `efiboot.img` via `mkfs.fat`/`mmd`/`mcopy`, `xorriso`, `.sha512`) |

Total: **3,895 lines** of Blood (including `workspace.blood` and all `package.blood` manifests).

## 2. Environment & Toolchain

- **CPU:** Intel Xeon E3-1230 v5 @ 3.40 GHz (Skylake, x86_64 AVX2)
- **OS / libc / Clang:** Linux x86_64, glibc 2.39, Clang 22.1.8
- **Rust baseline:** workspace `release` profile (`opt-level = 3`, `lto = true`, `strip = true`), built with `cargo build --release -p recboot --bin rec-power -p recguest --bin recguest -p release-key --bin levitate-release-key -p recstrap --bin recfstab -p reciso --bin reciso` (52.42 s)
- **Blood:** `blood 0.0.25` (store vintage `#e480e909`), default native release build (`blood build <entry> -o ../.artifacts/blood/<bin>`)
- **Harness:** [`blood/bench/compare.py`](../blood/bench/compare.py) (raw output saved to `/tmp/blood-bench-results.json`)
- **Note on load:** All tables in §§3–6 come from the clean, uncontended run of `blood/bench/compare.py`. A separate Linux kernel build started on the host immediately afterwards, so follow-up isolated profiling of `reciso`'s UKI phase and re-running `/usr/bin/time -v` was skipped rather than reporting contended numbers.

## 3. Parity Verification

**40 / 40 automated parity checks passed, 0 failed:**

- `rec-power` (12/12): `--version`, `--help`, no action, `-fnp`, `-z`, `-d abc`, `-d5`, symlinked `poweroff --help`, `shutdown --help`, `shutdown -r +5 bye`, `shutdown 12:00`, `shutdown -c` — byte-for-byte identical stdout, stderr, and exit codes.
- `recguest` (6/6): `--version`, `--help`, `--bogus`, `--port`, missing default port, plus 8-frame QMP Unix socket session (`0xFF` input flush, `guest-ping`, `guest-sync`, `guest-sync-delimited` leading `0xFF`, `guest-info`, `guest-shutdown --dry-run-shutdown`, unknown mode, `guest-exec` refusal, invalid JSON, missing `execute`).
- `levitate-release-key` (10/10): no args, `--help`, bad command, plain-key refusal, `public`, `paper`, deterministic Ed25519 cross-tool sign/verify (Rust ↔ Blood, identical `.sig` bytes), **`age-encryption.org/v1` scrypt (`N=2^18`) cross-tool encrypt/decrypt both ways** (Rust → Blood and Blood → Rust via PTY `/dev/tty`), `token-encrypt` + `token` tty-stdout refusal on both Rust and Blood.
- `recfstab` (7/7): `--version`, `/`, `/ --json`, `/ -U`, `/nonexistent`, `/nonexistent --json`, `/etc/passwd` — exact exit codes (`0`, `1`, `2`, `27`) and identical JSON error payloads.
- `reciso` (5/5): `--version`, full end-to-end 2-UKI UEFI ISO build against `.artifacts/kernel/acorn/current-bundle/staging/boot/vmlinuz` and `/usr/lib/systemd/boot/efi/{systemd-bootx64.efi,linuxx64.efi.stub}` — identical `xorriso -find` tree (21 entries), byte-identical `loader.conf` and `entries/*.conf`, valid `.sha512` matching ISO digest, and `--no-checksum` removing stale `.sha512`.

## 4. Binary Sizes

| Tool | Rust (LTO + stripped) | Blood (raw) | Blood (after `strip`) | Delta (stripped) |
|---|---:|---:|---:|---:|
| `rec-power` | 347.6 KiB | 555.1 KiB | 554.8 KiB | +59.6% |
| `recguest` | 432.3 KiB | 619.1 KiB | 618.8 KiB | +43.1% |
| `levitate-release-key` | 1,086.0 KiB | 743.1 KiB | 742.8 KiB | **-31.6%** |
| `recfstab` | 859.5 KiB | 707.1 KiB | 706.8 KiB | **-17.8%** |
| `reciso` | 946.0 KiB | 835.1 KiB | 834.8 KiB | **-11.8%** |

Blood ships binaries effectively pre-stripped (~0.3 KiB stripped delta) with a ~500 KiB runtime baseline. On the two smallest tools Rust is smaller; on all three larger tools (`levitate-release-key`, `recfstab`, `reciso`) Blood is **12%–32% smaller** than Rust LTO+stripped.

## 5. Build Times & Cold CLI Startup

### Build times (from clean Blood compile)

| Tool | Blood `blood build` wall time |
|---|---:|
| `rec-power` | 13.38 s |
| `recguest` | 4.51 s |
| `levitate-release-key` | 12.74 s |
| `recfstab` | 13.09 s |
| `reciso` | 10.33 s |
| **All 5 Rust baselines (`cargo build --release`)** | **52.42 s** |

Total Blood wall time across the 5 sequential builds was ~54.1 s (comparable to Rust's single parallel workspace invocation). Full `blood check` CPU time across all 5 packages was `0.71 s` user + `0.15 s` sys (11.7 s wall while the host kernel build was running).

### Cold startup (`--version`, 100 runs after 5 warmups)

| Tool | Rust median (p95) | Blood median (p95) |
|---|---:|---:|
| `rec-power` | 1.906 ms (3.019 ms) | 2.000 ms (3.043 ms) |
| `recguest` | 1.987 ms (3.012 ms) | **1.481 ms** (2.852 ms) |
| `levitate-release-key` | 2.026 ms (3.103 ms) | **1.842 ms** (2.875 ms) |
| `recfstab` | 1.946 ms (3.188 ms) | 1.973 ms (3.073 ms) |
| `reciso` | 1.853 ms (2.984 ms) | **1.764 ms** (2.437 ms) |

Startup latency is essentially tied (~1.5–2.0 ms), dominated by Linux exec + dynamic linker overhead.

## 6. Real Workload Benchmarks

| Workload | Rust | Blood | Comparison |
|---|---:|---:|---|
| `rec-power`: symlink `shutdown -r +5 maint` (100x, median) | 1.971 ms (p95 2.952 ms) | **1.747 ms** (p95 2.965 ms) | Blood **1.13x faster** |
| `recguest`: 20,000 sequential QMP reqs over Unix socket | 4,225 req/s (mean 235.67 µs, p99 929.75 µs, **1,968 KiB** VmHWM) | **4,270 req/s** (mean 233.16 µs, p99 913.60 µs, **1,876 KiB** VmHWM) | Blood **1.01x faster**, **4.7% lower RSS** |
| `levitate-release-key`: `sign` 64 MiB (3x, median) | 1,109.40 ms (68,224 KiB*) | **693.83 ms** (67,664 KiB*) | Blood **1.60x faster**, ~same RSS |
| `levitate-release-key`: `verify` 64 MiB (3x, median) | 832.60 ms | **516.87 ms** | Blood **1.61x faster** |
| `levitate-release-key`: `verify` 1 MiB (30x, median) | 14.43 ms | **9.46 ms** | Blood **1.53x faster** |
| `levitate-release-key`: `age` encrypt (`scrypt N=2^18`, 3x, median) | **1.116 s** | 1.185 s | Rust **1.06x faster** |
| `levitate-release-key`: `age` decrypt (`scrypt N=2^18`, 3x, median) | **1.050 s** | 1.139 s | Rust **1.08x faster** |
| `recfstab`: live `/` plain (20x, median) | **48.48 ms** (16,844 KiB*) | 50.99 ms (16,844 KiB*) | Rust **1.05x faster** (dominated by `swapon`/`lsblk`/`blkid` subprocesses) |
| `recfstab`: live `/` `--json` (20x, median) | **47.90 ms** | 48.87 ms | Roughly tied (+2.0%) |
| `reciso`: 32 MiB rootfs + 2 parallel UKIs + `.sha512` (3x, median) | **2.307 s** | 4.568 s | Rust **1.98x faster** (see note below) |

*\*`os.wait4()` `ru_maxrss` measured separately on the same host (because `/usr/bin/time` is not installed); Python parent floor for tiny `--version` runs was 11,244 KiB, so only the larger workload RSS figures (`68 MB`, `16.8 MB`) and `recguest`'s `/proc/<pid>/status` `VmHWM` (`1,968` vs `1,876 KiB`) are meaningful.*

### Key Takeaways

1. **Blood matches or beats Rust in CPU-bound and daemon workloads:** `recguest` matched throughput and used **92 KiB less peak RSS** over 20k live QMP requests, and `levitate-release-key` was **1.53x–1.61x faster** at Ed25519 + SHA-256 signing/verifying on 1 MiB and 64 MiB files (likely helped by Blood targeting x86-64-v3 + Clang 22 codegen vs Rust's default portable `sha2` crate target without `target-cpu=native`).
2. **Binary sizes favor Blood above ~500 KiB:** Blood has a slightly larger fixed runtime than Rust for tiny single-file tools (`rec-power`, `recguest`), but was **12%–32% smaller** than LTO+stripped Rust on the three feature-richer tools.
3. **`reciso` (2.307 s Rust vs 4.568 s Blood) warrants isolated re-profiling:** The ~2x gap suggests Blood's `std.tasks.par_map` calling `std.sys.Process.run_status("ukify")` may be serializing or contending during parallel subprocess execution. An idle re-profile comparing `std.tasks.par_map` against `std.sys.spawn_io` (spawning all `ukify` children before waiting) was deferred because a concurrent kernel build started on the host.
4. **Notable Blood `v0.0.25` ergonomic/correctness details encountered:**
   - `std.os.args()[0]` is the first *argument*, not `argv[0]`; `rec-power` reads `/proc/self/cmdline` up to the first NUL byte for symlink dispatch (`poweroff`/`reboot`/`halt`/`shutdown`).
   - `std.crypto` already includes Ed25519, SHA-256/512, scrypt, HKDF-SHA256, HMAC-SHA256, and ChaCha20-Poly1305, making a ~250-line byte-compatible `age-encryption.org/v1` implementation straightforward.
   - `std.os.unix_connect` is built in, simplifying `recguest`.
   - `std.sys.Fs` has `stat_follow_os(OsPath)` (not `stat_follow(str)`).
   - `catch` arms with multiple statements require `{ ... }`, and catch-all arms over multiple error types cannot inspect fields directly.
   - Zero `test "..."` blocks are present in `blood/`, respecting the workspace rule in `AGENTS.md`.
