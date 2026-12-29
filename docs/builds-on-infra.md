# Kernel and system builds on infra: the plan

Status: **2026-12-29: the machine exists (step 1 of section 4) and the store is being copied (step 2). No build has run on it.** Its scripts and README are in
`.artifacts/infra-build/`, a checkout of the repository `LevitateOS/build-machine`. Until step 4 has passed, every build runs on the development computer
(`levitate-dev`). Afterwards it only holds the code, compiles single programs, and signs and publishes.

## 1. The choice: a build machine, not a build on infra itself

`infra` runs LevitateOS 1.3 and does other work. A build cannot simply run there:

- The builder needs root without a password (`sudo -n`, `xtask/src/util/distro_builder.rs`). infra asks for one.
- infra lacks part of the tools (`mkfs.erofs`, `xorriso`, `flex`, `bison`, `bc`, libvirt), and `/usr` is read-only there.

So the builds get **one virtual machine on infra** with Rocky Linux 10, the system of the development computer, as the test
machine already is one (`.artifacts/infra-vm/`).

| Way | For | Against |
| --- | --- | --- |
| **A build machine (chosen)** | No password from the owner. Root in it cannot touch infra. The same tools as today | A little slower than infra itself. Takes disk and memory while it runs |
| On infra itself | Fastest | Passwordless root on a computer that does other work, and the missing tools must be made as recipes first |
| A container on infra | Small | Not root of the real computer; whether Ginux's privileged part works there is unknown |

This is where builds run, not what our systems are made of: Rocky is the build computer today too.

## 2. The machine

| | |
| --- | --- |
| Processors, memory | 14 of 16 threads, 40 of 62 GB |
| Disk | grows to at most 300 GB; about 660 GB is free on infra |
| Account and folder | the same user name and `~/Projects/LevitateOS`. The path must be equal: it ends up in our programs, and their digests are part of every cache key. Another path rebuilds everything |
| Toolchain | the same Rust version, and the packages `cargo xtask doctor --packages dnf` lists, plus those of the kernel build |
| Code | cloned from GitHub. All repositories are public, so it needs no login |
| Virtual machines inside it | possible (infra allows it), so `cargo xtask test` and the release tests run in it unchanged |
| Reaching it | `ssh infra`, then a command into the machine, with scripts like those of the test machine. No tunnels |
| **Not in it** | the release key, the GitHub login, any password or token |

A build runs as a service inside the machine, so it goes on when the connection ends. When nothing builds, the machine is
off. The build machine and the test machine do not run a heavy job at the same time.

## 3. How a build goes then

1. Push the code, as today. The build machine takes exactly that commit.
2. It builds, and tests where a test is asked for. The same commands as today: `cargo xtask build kernel`, `build release`,
   `prebuilt build`, `gate run`.
3. The results come back to the development computer, to the same paths.
4. **Signing and publishing stay on the development computer**, with the commands of today.

| Result | What comes back | Watch out |
| --- | --- | --- |
| Kernel | the packaged files, then `kernel publish --upload --from upload` | the module signing key in the build folder is never copied, and is deleted **in the build machine** once the upload is done. Today the upload step deletes it, which then runs on the other computer |
| Prebuilt | its folder in `.artifacts/prebuilt` | |
| System release | the release folder, the gate report, the scenario results, and only the source files that `LevitateOS/sources` does not have yet | `release publish` reads these from fixed paths. They are the same on both, so they fit |

A release folder is about 4 GB. The line between the two computers does 12 MB a second today, so that is about 6 minutes. The
network port of the development computer runs at 100 Mbit while infra's runs at 1000. A cable or a switch port may be all
that is wrong; repaired, everything here is up to ten times faster.

## 4. The work, in order

1. **Make the machine.** Install it once, keep a clean base, write the small scripts (`start`, `stop`, `run`, `get`). About an
   hour of an agent, no build.
2. **Copy the store and the caches** (about 80 GB: `store`, `cache`, `kernel`, `ginux-env`, `rpm-cache`), so that the first build does not
   start from nothing. About two hours at today's speed, in the background, before anything is deleted here. AcornOS's
   downloads stay out: it is on hold.
3. **One command**, written on 2026-12-29: `cargo xtask build` on the development computer builds the image on the build
   machine, `--here` on this one (docs/release-runbook.md, section 6). It makes everything the newest first (**hard rule, the
   owner, 2026-12-29**): packages, every recipe of the system, our own programs. The programs that changed are built on the
   build machine and published from here. What cannot be made the newest stops the build. The program knows the build machine by
   its host name, `levitate-build`, which `setup/user-data` gives it. There, nothing is moved and what is old refuses.
   `cargo xtask build kernel` and `prebuilt build` still build where they are started.
4. **Try it on the smallest real thing:** one prebuilt that is needed anyway. The key it gets must be the key that this
   computer computes. This shows that path, tools and cache fit.
5. **Texts:** `AGENTS.md`, `docs/release-runbook.md`.
6. **Clean up here** (section 5).
7. The first kernel and the first system image run there when the owner asks for them. Not for this plan: until then, those
   two are untested on the build machine.

## 5. What this frees on the development computer

Only after step 4 passed, and after checking that `LevitateOS/sources` has every source of the published releases.

| Folder in `.artifacts` | Size |
| --- | --- |
| `store` | 52 GB |
| `work` | 51 GB |
| `cache` | 15 GB |
| `ginux-env` | 11 GB |
| `kernel` | 10 GB |
| `rpm-cache`, `apk-cache` | 7 GB |
| **Together** | **about 146 GB** |

Kept: `prebuilt`, `releases-cache`, and whatever single-program builds here turn out to need (part of `cache` and `ginux-env`
may have to stay; step 4 shows it). With the 79 GB freed on 2026-12-29 the disk goes from 81% full to about 30%.

## 6. What can go wrong

- **The first build misses the cache.** Then it takes hours instead of minutes, once. Step 4 shows it early, on something small.
- **infra restarts or is updated during a build.** The build stops. Kernel and system builds go on from their last finished step.
- **infra's disk is one disk too.** The one-heavy-job rule holds there as well; the queue runs inside the build machine.
- **infra is lost.** Everything in the build machine can be made again: code from GitHub, sources from `LevitateOS/sources`.
  Nothing exists only there.
