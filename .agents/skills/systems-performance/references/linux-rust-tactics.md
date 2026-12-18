# Linux & Rust Systems Performance Tactics

On-demand reference for [SKILL.md](../SKILL.md). Load when designing or verifying low-level Linux I/O, filesystem, process, network, or Rust concurrency changes.

---

## 1. Fast, Low-Friction Diagnostics (Without Full Rebuilds)

- **Syscall count & latency breakdown (finds `O(N × depth)` `lstat`/`openat` storms and `fsync` stalls):**
  ```bash
  strace -fc -e trace=file,desc,process,network <command>
  ```
- **Exact storage bytes read/written (kernel `/proc/<pid>/io`, catches hidden multi-pass reads/writes bypassing page cache assumptions):**
  Read `rchar`, `wchar`, `syscr`, `syscw`, `read_bytes`, `write_bytes` around phases (Recipe already exposes `system::process_io()` and `RECIPE_TIMING=1`).
- **Hardware counters & context switches:**
  ```bash
  perf stat -d <command>
  ```
  High `context-switches` + low `CPUs utilized` = off-CPU bottleneck (I/O barriers, ptrace supervision, lock/poll serialization, serial network waits).
- **On-CPU sampling (release/opt-level 3 binaries with frame pointers or debuginfo):**
  ```bash
  perf record -F 999 -g -- <command>
  perf report --stdio --no-children
  ```
- **Off-CPU wait stacks (where wall-time vanishes while threads sleep):**
  Use `perf record -e sched:sched_stat_sleep -e sched:sched_switch -e sched:sched_process_exit -g` or `bpftrace` off-CPU histograms on `finish_task_switch`.

---

## 2. Filesystem & VFS Multipliers on Linux

### A. Same-Filesystem Tree Composition (`O(1)` Inode Operations vs `O(bytes)` Copies)
- **Stage beside the destination (same `st_dev`):** Always place temporary unpack/staging directories on the target directory's filesystem (e.g., `dest.parent().join(".staging-...")`, not `/tmp` when `dest` is under `/var` or `/mnt`), so publication is an atomic `rename()` or `hard_link()` with zero data block copies.
- **Reflink fallback (`ioctl(fd, FICLONE, src_fd)`):** When distinct mutable inodes are required on XFS/Btrfs/bcachefs, try `FICLONE` before falling back to user-space read/write copy loops.
- **Check movability before pre-hashing:** If a staging path only needs a pre-move digest check when `md.nlink() == 1 && parent_dev == md.dev()`, check metadata *first* so cross-FS copies hash once in flight rather than pre-hashing and re-hashing during copy.

### B. Killing Metadata & Path-Resolution Amplification
- **Ancestor memoization / `openat`:** Resolving 25,000 paths of depth 5 from a root executes ~125,000 `lstat` calls on the same ~500 directories. Either keep open `O_PATH | O_DIRECTORY` descriptors per directory or memoize verified real-directory prefixes per phase (invalidating only on explicit directory-to-file type changes).
- **Reuse directory-walk metadata:** On Linux, `walkdir` gets `d_type` from `getdents64` for free, and `entry.metadata()` performs at most one `lstat`. Calling `fs::symlink_metadata(entry.path())` after `entry.metadata()` doubles the `lstat` count.
- **Operate on open file descriptors:** Prefer `file.set_permissions(...)`, `fchmod`, `fchown`, and `fsetxattr` on the already-open `OwnedFd`/`File` over path-based `fs::set_permissions(&path)` after close.

### C. Durability Barriers (`fsync` & `syncfs`)
- One per-file `fsync` across 10,000 files forces 10,000 storage journal commits (seconds to minutes even on NVMe).
- **Group commits:** Write all staged files, then either issue batched `sync_files` over the dirty descriptors or a single phase `syncfs(root_fd)` before flipping the journal/receipt pointer.
- **Amortize transactions:** `N` back-to-back root mutations each doing `stage → syncfs → commit → syncfs` pay `2N` whole-filesystem flushes. Coalesce compatible multi-package mutations into one staged plan, or defer post-transaction cache generation (`effects`, `ldconfig`) until the end of the batch.

---

## 3. Archives, Hashing & Compression

- **Single-pass streaming (Tee-Hash):** Wrap `Read` or `Write` so decompression, disk write, and SHA-256 update happen on the same in-cache 256 KiB–1 MiB slice. Re-reading a 900 MB archive from disk after writing it evicts cache and doubles I/O time.
- **Parallel verification (`hash_all`):** Whenever multiple existing files must be hashed (tree capture, `observe`, `write_tar`, movable staging), collect all `(index, path)` pairs first and hash them via a bounded work-stealing thread pool (`clamp(1, 16)`), grouping duplicate `(dev, ino)` hardlinks so each inode is read once.
- **Parallel archive unpacking with deterministic replay:** When `N` archives must compose into one tree in strict pin order, decompress and extract archives concurrently into per-package directories on the same filesystem, recording each archive's member list in memory, then replay/hardlink them into the target tree sequentially in pin order and unlink each staging directory immediately.
- **Buffer sizing:** `flate2`, `zstd`, `xz2`, and `tar` default to 8 KiB–32 KiB reads. Wrap underlying `File` handles in `BufReader::with_capacity(256 * 1024, file)` and use `256 KiB–1 MiB` copy buffers (heap-allocated `vec![0u8; ...]`, not large stack arrays on worker threads).

---

## 4. Concurrency, Subprocesses & Network

- **Work-stealing over static chunks:** `slice.chunks(ceil(N / workers))` stalls whenever package/file sizes are skewed (one worker gets three 150 MB packages while seven workers finish 10 KB packages in 20 ms). Always dispatch indices through an `AtomicUsize::fetch_add(1, Ordering::Relaxed)` into pre-sized output slots so results reassemble in deterministic input order.
- **Connection pooling (`ureq::Agent`):** Every fresh `Agent` pays DNS + TCP + TLS 1.3 handshake RTTs and forfeits HTTP keep-alive. Pool `Agent` instances per worker thread (`thread_local!`), resetting per-request hop/grant state cleanly before each request.
- **Subprocess & IPC discipline:**
  - Never chain `K` independent read-only CLI queries sequentially in a GUI or orchestrator; spawn them concurrently and apply parsed results in deterministic step order.
  - Never use fixed 20–250 ms `thread::sleep` polling loops on `Child::try_wait()`; block in `wait()` when no deadline/cancellation applies, use `poll()` on pipes/pidfds where possible, or use exponential backoff (`2 ms → 4 ms → 8 ms → 16 ms → 25 ms`).
