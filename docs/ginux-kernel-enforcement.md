# Ginux: let the Linux kernel enforce the rules

Status: **steps 1 to 4 are built and merged, and switched off** (see the state note in section 7).
The text and times below are the design. The prototype was written only to measure and compare
(`docs/ginux-kernel-enforcement/prototype.c`).

## 1. In short

A recipe that starts programs runs inside Ginux. Ginux stops the program at every request it
makes to the system, and one supervisor looks at each request. That is what makes it slow.

**The plan:** give the Linux kernel the rules before the program starts, and let it refuse what
is not allowed. Ginux is asked only about the few requests it must answer itself.

Measured on 28 December 2026 (8 cores, quiet computer; the time a person waits):

| Work | Without Ginux | Ginux today | Prototype | Faster |
|---|---|---|---|---|
| Unpack an archive | 0.06 s | 1.40 s | 0.08 s | 17x |
| Pack, unpack and read 4,000 small files | 0.22 s | 4.58 s | 0.25 s | 18x |
| Write 20,000 small files | 0.63 s | 7.26 s | 0.57 s | 13x |
| `configure` of dosfstools | 2.28 s | 10.75 s | 2.30 s | 4.7x |
| Compile musl, 8 at a time | 8.5 s | 39.7 s | 8.5 s | 4.7x |
| Start 1,000 programs | 0.78 s | 2.97 s | 0.80 s | 3.7x |

- **More than 10x for work on many files, and 4 to 5x for whole builds.** Pure calculation gains
  almost nothing: Ginux hardly slows it down today.
- "Ginux today" already has the faster memory copies of `LevitateOS/ginux` pull request 7.
- This is the time inside a run. Starting and ending a run (2.4 to 2.7 seconds for a trivial
  build, measured on 27 December under load) stays as it is. A small recipe therefore gains less.
- Not measured: a whole install of a real recipe, a kernel build, an image build.

**Recommendation:** build it as a second way to run beside today's, in our fork, and switch
Recipe over only after the tests of section 7. First ask Greg Kurtzer whether he wants it: his
plan says that such a change needs the owner's decision (section 8).

## 2. What Ginux does today

- The filter that Ginux installs sends every request but one to the supervisor
  (`tools/ginux/crates/ginux-init/src/supervisor.rs`, `install_trace_filter`). It is one thread
  for all programs of the run, so more cores do not help it.
- For most requests the supervisor then lets the kernel do the work. Of the 202 requests in the
  list Recipe uses, 168 go on to the kernel, 32 get an answer from Ginux (mostly "who am I") and
  2 are always refused.
- Ginux's own audit came to the same conclusion on 22 December (`tools/ginux/ROOT_IDEA_AUDIT.md`,
  "every system call stops in a userspace supervisor").

What Recipe needs from Ginux is much less than what Ginux can do: one build program with its
children, the folders `/work` and `/out`, sealed inputs, no network or some TCP ports, an end
result, and the reason for a refusal. It never starts systemd in it. **This design covers only
that.** Everything else stays on today's way.

## 3. The design

Before the first program starts, Ginux sets up, in this order:

1. **Own process, mount, name, message and cgroup namespaces**, and an own network namespace when
   no network is granted. The run sees only its own processes, and has no network at all.
2. **The instance's root with `pivot_root`**, and a `/proc` that shows only the run's processes
   (`subset=pid`). Files about the computer, such as `/proc/cpuinfo`, are absent. Today they are
   refused.
3. **An id map: 1000 inside is 65534 outside.** The kernel then gives the answers that Ginux makes
   up today, for "who am I" and for the owner of a file. Nothing has to stop for it.
4. **Landlock** (the kernel's own file and network rules): read everything, write only in `/work`,
   `/out`, `/tmp` and `/dev/null`, connect only to the granted TCP ports. The contract does not grant
   `/tmp`, but it works today and many programs count on it, so it has to be granted by name.
5. **No new rights** (`NoNewPrivs`), no capabilities, and a limit on the number of processes with a
   cgroup.
6. **A list of allowed requests** (seccomp), made from the same Ginux contract as today. Where Ginux
   today looks at an argument, the list does too: kinds of socket, fast-open flags, clone flags,
   terminal requests, setuid bits, special files.

A refused request goes to a small supervisor, which writes it in the log and returns the error.
It also answers the few requests that would show facts about the computer, such as the amount of
memory. All other requests never leave the kernel.

**What does not change:** the recipe format, the contract and its digest, the image, copying
inputs in and results out, the commands Recipe calls, the guard, and the result record.

**How it is chosen:** `[execution] backend = "kernel"` beside `"ptrace-native"`. Recipe names the
backend in `src/inputs/config.rs` and in the guard's fixed list. If the kernel lacks a feature, the
start fails with a clear message; it never runs with fewer rules. Which backend ran is in the log.

**Our kernels have it all.** The features are in the shared kernel configuration, and the two
kernels we ship (6.18 and 7.3) are newer than the 6.12 this was tried on.

## 4. What gets better, and what gets weaker

**Better**
- The check and the action are one step in the kernel. Today they are two, and much of Ginux exists
  to keep a program from changing something in between.
- Rules that exist but are not applied today become real. In the comparison, Ginux let a program
  create files in `/home`, which the contract does not grant.
- Sealed inputs are protected by the kernel, not by a check of path names.
- A build may start more than 128 programs at once. The prototype ran 300; in Ginux today, 140 ended
  the run.
- Every refusal can be in the log. Today the log stops after 8,192 events, so in a real build a
  later refusal is missing.

**Weaker**
- **Allowed requests are no longer in the log.** Recipe uses the log only to explain refusals. For a
  file or port that Landlock refuses there is no log line on 6.12; newer kernels can report it, and
  that still has to be worked out. Today Ginux does log a refused file.
- **More of the kernel is within reach**: a real `/proc`, namespaces and Landlock itself. A fault
  there could let a program out. Ginux today also hands most requests to the kernel, but it checks
  the arguments first. This is the main reason for the high risk.
- The real kernel version is visible, and so are some paths in `/proc/self/mountinfo`.
- Some errors have another number: a refused write is "permission denied" instead of "operation not
  permitted", a hidden file is "not found".

**The same as today:** a granted port is open to every address, not only the declared one. And the
memory limit is not applied: with a limit of 4 GiB, a program could reserve 5 GiB in both.
`tools/recipe/docs/runtime-limits.md` says it is applied; that text is wrong today.

## 5. What was compared

One program (`docs/ginux-kernel-enforcement/probe.c`) tries 120 things: files, inputs, ids, `/proc`,
processes, dangerous requests and networks. It ran unchanged without a sandbox, in Ginux and in the
prototype, with and without a granted port.

- With a port granted, 66 of the 120 results are the same to the letter. Most others are another error
  number for the same refusal.
- **Everything that Ginux refused and that protects the computer was refused by the prototype too**:
  the inputs, devices, mounts, new namespaces, tracing, kernel modules, `bpf`, `io_uring`, raw and UDP
  sockets, listening, other ports, and three ways around the port rule with TCP fast open.
- **What the prototype allowed and Ginux did not** stays inside the run: reading its own processes in
  `/proc`, lowering its own priority, extended attributes on its own files, signals to its own first
  program, a Unix socket without a connection. Extended attributes should be refused in the real
  version, so that a result cannot depend on them.
- When the supervisor is killed, everything in the run ends at once, in both. The same when the first
  program ends.
- Moving the sealed `/inputs` folder aside was refused also when the program owns the root folder.

**Limits of this test.** It is a comparison, not a security review. It ran in a user namespace on a
development computer, not as root through Ginux's helper. The process limit was not tried here, and
the argument checks are not complete. No real recipe has run in it.

## 6. When something goes wrong

| What | What happens |
|---|---|
| The kernel lacks a feature | The run does not start, and the message names the feature |
| The supervisor dies | The kernel ends every program of the run |
| A request the list does not know | Refused, and in the log |
| A program starts endless copies | The process limit refuses the next one. Today Ginux has room for 128 programs, and one more ends the whole run |
| A recipe breaks on the new way | Recipe can go back to today's way, which stays installed |

Recipe must not go back by itself: a program could then choose the way that suits it. A person or
their agent does it, for one run.

## 7. The work, its risk and its tests

**Win: high. Risk: high**, because it replaces the wall around code we do not trust.

1. **In our Ginux fork:** the new backend, used by nobody. Ginux's existing tests stay as they are.
2. **The escape tests:** make Ginux's own file, network and process tests run on both backends, and
   add the 120 comparisons. A difference is either accepted by name or is a fault.
3. **A review by somebody who did not build it**, looking only for ways out.
4. **In Recipe:** the backend name, the guard, reading refusals from the new log line, and the manual.
   Two tests look at the log's exact text and change with it.
5. **Compare:** all Recipe tests on both ways, then a few real recipes with the same result files on
   both, then a kernel build.
6. **Switch:** the new way becomes Recipe's normal way. Today's way stays for one release.

**State on 28 December 2026:** steps 1 to 4 are merged: the backend in our Ginux fork (`ad662f9b`,
LevitateOS/ginux#8) and the option `recipe --ginux-backend kernel` (`c7be758`, LevitateOS/recipe#5).
**It is off by default and has reached no computer:** `tools/ginux` still names `f6a1e597`, and so do
the releases. Four reviews found no way out. What they did find is fixed or written down in the fork's
`docs/kernel-backend.md`. One gap stays open: a run can change the mode of its own root folder, and so
keep later runs in that root from starting. 73 of Recipe's tests pass on both ways, and the BusyBox
recipe took 211 instead of 421 seconds. Not done for step 5: Recipe's full 196 tests, more real recipes
and a kernel build. They wait until work on AcornOS starts again.

**Stop and keep today's way if** a real recipe needs a request stopped that programs make all the time
(opening or reading files), or if an escape test that passes today cannot pass without that.

**How it reaches a computer:** Ginux is part of the system release, and an app update of Recipe is
refused when it needs another Ginux than the release has. So steps 1 to 5 change nothing for anyone,
and step 6 goes with a system release that is made anyway.

Steps 1 to 4 need no image. Step 5 uses an existing image and the kernel build that a release needs
anyway.

Found on the way, to fix apart from this: `tar -cf` fails inside Ginux today, because the old request
`creat` is not in its list.

## 8. What the owner decides

1. **Build it?** Recommended: yes, steps 1 to 3 first, then look again with the results.
2. **Greg first?** Recommended: yes. Ginux is his project, and his plan calls a kernel-enforced version
   a decision for a human (`tools/ginux/hdae/gates-deferred/11-performance-characterization.md`). A
   short message with the table of section 1 is enough. If he does not want it, it stays in our fork,
   and then we maintain a second backend ourselves.
3. **Give up the log of allowed requests?** Recommended: yes. It is already cut off after 8,192 events.
