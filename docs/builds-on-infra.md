# Kernel and system builds on infra

Builds run in a virtual machine on `infra` with EmberOS 1.4. Its scripts and README are in `.artifacts/infra-build/`, a
checkout of the repository `LevitateOS/build-machine`. The development computer holds the code, and signs and publishes.

On the EmberOS machine, up to 2027-01-02, these have run: one tool compiled in Ginux (`recguest`, byte-identical to
the copy built on the Rocky machine) and the download of the kernels of LevitateOS, EmberOS and AcornOS. **No system
image, no kernel build, no gate and no test in a virtual machine has run on it.**

## 1. Why a machine, and not infra itself

`infra` does other work. The builder needs root without a password (`sudo -n`), and infra lacks part of the tools. In a
virtual machine root cannot touch infra, and the builds run on a system of ours.

## 2. The machine

| | |
| --- | --- |
| Processors, memory | 14 of 16 threads, 40 of 62 GB |
| Disks | the system (60 GB, made again from a clean copy at any time) and the data (`~/Projects`, up to 300 GB) |
| Account and folder | the same user name and `~/Projects/LevitateOS`. The path must be equal: it ends up in our programs, and their digests are part of every cache key |
| Host name | `levitate-build`: `cargo xtask build` knows the machine by it |
| Tools | the recipe `dev-images` with what it brings, and rustup and bun at the development computer's versions |
| Code | cloned from GitHub. All repositories are public, so it needs no login |
| Reaching it | `ssh infra`, then a command into the machine. No tunnels |
| **Not in it** | the release key, the GitHub login, any password or token |

A build runs as a service inside the machine, so it goes on when the connection ends. When nothing builds, the machine is
off. It does not run a heavy job while the test machine does.

The Rocky Linux machine it replaces is still in `~/levitate-build/` on infra, with its scripts in `rocky/`. Only one of
the two runs at a time. Its store and caches were copied; its `work`, `out` and `parts` folders were not.

## 3. How a build goes

`cargo xtask build` on the development computer (docs/release-runbook.md, section 6): the build machine takes exactly
the pushed commit, compiles the programs that changed, and builds the image. `--here` builds on the development computer.

| Result | What comes back | Watch out |
| --- | --- | --- |
| Kernel | the packaged files, then `kernel publish --upload --from upload` | the module signing key in the build folder is never copied, and is deleted **in the build machine** once the upload is done |
| Prebuilt | its folder in `.artifacts/prebuilt` | its key must be the one the development computer computes: a file or mode there that git does not have changes it |
| System release | the release folder, the gate report, the scenario results, and only the source files that `LevitateOS/sources` does not have yet | `release publish` reads these from fixed paths. They are the same on both |

A release folder is about 4 GB. The line between the two computers did 12 MB a second on 2026-12-29, about 6 minutes.

## 4. What can go wrong

- **infra restarts or is updated during a build.** The build stops. Kernel and system builds go on from their last
  finished step. infra has lingering off for its user: the machine ends if that user's last session on infra ends.
- **infra's disk is one disk too.** The one-heavy-job rule holds there as well; the queue runs inside the build machine.
- **infra is lost.** Everything in the build machine can be made again: code from GitHub, sources from
  `LevitateOS/sources`. Nothing exists only there.
