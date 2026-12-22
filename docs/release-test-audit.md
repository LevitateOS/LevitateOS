# Audit of the release tests of all four systems

16 December 2026. LevitateOS, EmberOS, AcornOS and AcornOCI. Audit and design
only: no code was changed and nothing was built or run.

## The short version

| Question | Verdict |
|---|---|
| **Are the systems tested equally?** | **No.** LevitateOS and AcornOS have the same 39 tests on paper. EmberOS has 28: eight of the eleven missing ones are justified, one is a small hole and two are a serious one. AcornOCI has none. In practice only LevitateOS was ever put through the release test, and no run has finished yet. |
| **Is it a separate subsystem?** | **Half.** The tests have their own folder and VM tool. But the list of tests lives inside the definition of the operating systems, so adding a test makes every finished ISO outdated. |
| **Do we use a framework?** | **Not an outside one.** We built most of one ourselves: a matrix, levels, reuse of results, reports, VM control, a check before publishing. |
| **Can we use an existing one?** | **Not for the whole.** openQA comes closest. It would mean rewriting 44 tests and running a server, and it knows nothing of your signing rule or your VMs in Cockpit. |
| **Do we need one?** | **No.** None of the parity gaps would be closed by it. They come from lists kept by hand and from one switch that turns off too much. |
| **Can we design one?** | **Yes, a small one, out of what exists.** One new rule: *what a system has decides what is tested.* A list by hand is then no longer possible, and leaving something out needs a written reason. |

## The most serious gaps

1. **AcornOCI is signed and published with no test at all.** The publish command
   takes whatever image file lies in the AcornOS release folder.
2. **EmberOS's own installation, with its server programs, is not in the release
   test.** That install was broken twice: in the published 1.0, and in 1.1,
   where only a hand run found it. Nothing checks the firewall, the web
   console or whether sshd stays on.
3. **`--allow-unverified` turns off every check at once.** Your rule is "only for
   missing hardware records, after the full VM test passed". The tool cannot
   enforce that. All four systems went out this way on 15 December, AcornOS 1.1
   with a desktop install that does not complete and EmberOS 1.0 with a first
   boot that had failed its test.
4. **EmberOS can never pass**, even with a perfect run: the check wants a real
   machine for it, and none is listed.
5. **The finished desktop system is hardly checked for health.** "Started up, no
   service failed" is tested on the bare system, not on the desktop install that
   people download. A desktop with disk encryption is never tested.
6. **AcornOS is judged less strictly** in a few places: start-up errors are not
   recognised, and after an update a service that did not start is not noticed.
7. **The special tests for stolen or wrong signing keys exist, but no level runs
   them.** On EmberOS nothing else covers this.

## Recommendation

Do not adopt a framework. First let LevitateOS 1.2 finish its run unchanged.
Then build the smallest version (6.10), about 800 new lines:

1. put EmberOS's server install and the signing key tests in the release test;
2. replace `--allow-unverified` with a switch that excuses hardware only;
3. give AcornOCI a Podman test, and refuse to publish an image that did not pass;
4. move the list of tests out of the system definition;
5. let each system's definition decide its tests, with a printed parity table.

Run EmberOS and AcornOS through the release test early: they have never been
through it, so expect real faults and several rounds.

## What you decide

- Build the smallest version, and may it start once 1.2 is out?
- Should `--allow-unverified` go completely? I advise yes.
- Which real machine is EmberOS checked on? If none, the file should say so, with
  the reason.

---

# Details

How to read the evidence. File and line references are to the coming code in
`lev-wt/gate-fixes` at `c2e2eb99` (submodules at the commits it names), unless
a path says otherwise. Every claim is one of three kinds:

- **[code]** read in the code or a committed file;
- **[run]** shown by a past run, a report or the progress log;
- **[inferred]** my conclusion from the two above, not shown directly.

Words used here: a **cell** is one test on one system in one mode (A/B or
mutable), one flavour (`base`: the bare system; `desktop`: the release medium
with its default software; the gate installs its test twin `test-release`,
the same system with a serial console for the harness) and one driver (`tools`: commands; `ui`: the install
screen). The **gate** is `cargo xtask gate run`. The **matrix** is
`testing/gate.toml`.

## 1. Parity

### 1.1 What the matrix asks for

Release level: 39 cells for LevitateOS, 39 for AcornOS, 28 for EmberOS, none
for AcornOCI. Nightly: 16, 16, 11, none. Both levels build five products per
system (`testing/gate.toml:18`). [code]

"Yes" means configured, not passed. What passed is in 1.4.

| Check (gate.toml line) | Mode, flavour | LevitateOS | AcornOS | EmberOS | Verdict on the gap |
|---|---|---|---|---|---|
| Five product builds (18) | | yes | yes | yes | |
| build-preflight, test-live-ssh, test-install-base (20–23) | | yes | yes | yes | |
| install (25, 30) | A/B and mutable, base | yes | yes | yes | |
| test-installed-boot (26, 31) | A/B and mutable, base | yes | yes | yes | Never on the desktop flavour: hole, all systems |
| automated-login, runtime, other-root (27–29) | A/B, base | yes | yes | yes | runtime never on mutable or desktop: hole, all systems |
| desktop-boot (39) | release medium, not installed | yes | yes | yes | |
| **install through the install screen (40, 43)** | A/B and mutable, desktop | yes | yes | **no** | **Hole, serious.** EmberOS has a default server set |
| login (41) | A/B, desktop | yes | yes | no | Justified: no login screen |
| session (42, 44) | A/B and mutable, desktop | yes | yes | no | Justified: no desktop |
| guest-session, suspend-lock (81, 82) | A/B, desktop | yes | yes | no | Justified: no desktop |
| release-media, install-guards (55, 56) | | yes | yes | yes | |
| encrypted (58, 59) | A/B and mutable, base | yes | yes | yes | Desktop with encryption is what most people install: hole, all systems |
| update (62, 78) | A/B and mutable | yes | yes | yes | |
| update-bridge (63, 79) | A/B and mutable | yes | yes | no | Mostly justified: it tests the change from the old signing key, which EmberOS never had. Small hole: installing after a key was withdrawn is then untested on EmberOS |
| machine-state-1.0 (67) | A/B, desktop | yes | yes | no | Justified: it tests leaving 1.0's read-only `/etc`, which EmberOS never had [inferred] |
| machine-state, settings-fallback, other-root-guard, machine-state-update (68–71) | A/B, base | yes | yes | yes | |
| ab-bad-boot-files, ab-held-back, ab-unhealthy-other, ab-lock (72–75) | A/B, base | yes | yes | yes | |
| group-mirror-fallback (76) | A/B, base | yes | yes | no | Hole, small: it installs `printing`, which EmberOS lacks, and reads only the Fedora and Alpine package lists (`group_mirror_fallback.rs:38-43`), not EmberOS's |
| machine-state-mutable, interrupted-change (77, 80) | mutable, base | yes | yes | yes | |
| busybox-reproducible (83) | | yes | yes | yes | |
| cold-fetch, after publishing (96, 97) | A/B and mutable | yes | yes | yes | Never passed on any system |
| **Server checks: sshd, port 9090, firewall, web console** | | n/a | n/a | **no** | **Hole, serious.** Named as "wanted, not yet a scenario" (35–38) |
| **Hardware record** (`testing/hardware/machines.toml`) | | 2 machines | 2 machines | **none listed** | **Hole, blocks publishing** (see 1.3) |

Checks that run once per gate run, not per system: `cargo xtask check`, the
TUI replays, `cargo deny`, Recipe's end-to-end suites (`gate.toml:104`). The
end-to-end suites run on the build machine only, so Recipe is tested as such on
neither musl nor an installed system; the cells that install programs cover
that in part. [code, inferred]

Two steps are written into every report as "skipped" and publishing accepts
that (`xtask/src/tasks/gate.rs:116`): **host checks** (the root tests of
recpart and recstrap, and recab and recupdate on test folders) and the
**desktop apps' stories**. So recpart's and recstrap's root tests, the four
desktop apps against real tools, recweb and recmcp are in no release test of
any system. [code]

**AcornOCI** has none of this. What it needs is listed in 1.3.

### 1.2 Scenarios that exist and no level runs

12 of 44. [code]

| Scenario | Verdict |
|---|---|
| **channel-trust** | Real hole. It checks that a wrong, withdrawn or unknown signing key is refused. It needs no VM. `update-bridge` tests part of this, but not on EmberOS, and not a stale or wrongly signed channel as thoroughly. |
| channel-compat-1.0 | Should run: checks that 1.0's own updater still reads today's update file. No VM. |
| esp-checks, esp-private, firmware-entry-prepopulated, shared-esp-foreign-fallback | Real hole, medium: installing next to another system and firmware that already has entries. Common on real laptops, and no hardware record covers it either. |
| loader-refresh, -same-version, -user-entry | Medium: replacing the boot loader on an installed system. |
| boot-other-no-efivars | Low. |
| release-1.0-cache-workaround, late-update-from-1.0 | Justified as it stands: they need a 1.0 install named by hand, which the matrix refuses (`gate.toml:84-87`). |

The comment at `gate.toml:84` gives a reason for some of these. Nothing checks
that the list of left-out scenarios is complete, so a new scenario that nobody
adds to the matrix is not noticed. A third hand-kept list, `in_test_all`
(`distro/contract/src/registry.rs:658`), decides what `test all` runs.

### 1.3 The serious gaps, per system

**EmberOS**

1. **Its own release medium with its default server set is never installed by
   the gate.** Lines 40 and 43 limit that install to the two desktop systems,
   although "desktop" here means "release medium with its default software", and
   EmberOS has one: network, firewall, manuals, filesystems, web-console
   (`distro/variants/ember/distro.toml:185`). [code] This exact install failed
   on EmberOS 1.1 on 15 December and was found only by a hand run. The
   published EmberOS 1.0 installer cannot finish it at all; the update scenario
   carries a workaround for that (`update.rs:278-286`). [run, code] The
   `update` cells do install the server set, but from the old 1.0 medium with
   that workaround, not from the medium about to be published.
2. **The install check itself looks away.** `install.sh:36` checks the default
   software only when the system has a desktop. On EmberOS a missing server set
   passes there. The later check at first boot does not look away
   (`mod.rs:1199-1226`), but no EmberOS cell reaches it with that flavour.
   [code]
3. **Nothing checks what makes it a server**: sshd after a reboot, the
   firewall, port 9090, the web console. [code]
4. **It can never pass the publish check.** `hardware_check` refuses a system
   without a required machine (`gate.rs:2549-2552`), and EmberOS has none in
   `machines.toml`. A perfect test run still ends in "add one", and then the
   only way to publish is the switch that turns everything off. [code]

**AcornOS**

1. **Its boot is judged less strictly.** The list of console lines that mean
   "this boot failed" has six entries for systemd and none for OpenRC
   (`expect.rs:42-50`), though the file says both systems "are judged by the
   same oracle" (`expect.rs:3`). A failure still shows, but later, as a
   timeout without a reason. [code]
2. **A printer queue is checked on systemd only** (`machine_state.rs:617`):
   whether a printer survives an update is unknown on AcornOS. AcornOS 1.1 was
   published with printing broken. [code, run]
3. **Becoming root in the desktop session** is tried for real with sudo; for
   doas only the rule is read (`session.sh:92-121`). The README gives the
   reason: doas takes a password from a terminal only. The harness can type on
   a terminal, so this can be closed. [code]
4. **After an update, a service that did not start is not noticed.** `update`,
   `cold-fetch` and `interrupted-change` ask OpenRC only for *crashed* services
   (`update.rs:864-868`, `interrupted_change.rs:286-290`); on systemd they
   require a fully healthy start. The first-boot check does it right for both
   (`test-scripts/lib/init/openrc.sh:15-18`), so the fix is to use that one
   everywhere. [code]

**AcornOCI**

1. **No automatic test at all.** `Container` is a product, but "no scenario
   takes it" (`registry.rs:9`), no level builds it, and a scenario cannot even
   name it as input. [code]
2. **It is signed and published on trust.** If `acornoci.oci.tar` lies in the
   AcornOS release folder, its digest goes into AcornOS's signed manifest; the
   only check is that the digest has 64 hex digits (`release/mod.rs:970-993`).
   `push_container` then pushes it as the version, `stable` and `latest`
   (`release/publish.rs:605-640`). The publish check looks at the AcornOS ISO
   only. Nothing says which commit the image was built from. [code]
3. This already happened: the image published with AcornOS 1.1 was built at
   another commit than the release. The digest turned out the same after a
   rebuild, but no tool asked. [run]
4. Copying the image into the release folder changes the folder that the gate
   compares before it reuses a build (`gate.rs:1553`), so the two will likely
   get in each other's way. [inferred]
5. What was tried, by hand and with rootless Podman only: pull, start, HTTPS,
   install and remove a program, stop and continue, a read-only container, no
   network, recmcp with two programs at once. Not tried: Docker, Podman as
   root, another account number than 1000 (`docs/recmcp/PLAN.md`, "Run so
   far"). [run]

**All systems**

1. **`--allow-unverified` turns off everything** (`gate.rs:2204-2217`): it
   returns before a single report is read. Your rule of 15 December is "only
   for missing hardware records, and only after the full VM test passed". The
   tool cannot tell those apart. [code]
2. **No test looks at a desktop install as a running system.**
   `test-installed-boot` ("start-up finished, no service failed") and `runtime`
   run on base installs only, though the desktop medium is what people
   download. On a desktop install only `update` and the never-passed
   `cold-fetch` look at failed services; `login`, `session`, `guest-session` and
   `suspend-lock` do not. The 1.0 runs in November did run the first-boot check
   on desktop installs, so this is a step back. [code, run]
3. **Hardware**: no record was ever made. The gate needs two machines each for
   LevitateOS and AcornOS. [code, run]
4. **A run can end in "passed" and still be refused.** A skipped cell does not
   count as a failure when a run ends (`gate.rs:1779-1788`), but the publish
   check refuses it (`report_passed`, `gate.rs:2358`). You would hear it hours
   later. [code]

### 1.4 What really ran

Seven gate reports exist, all for LevitateOS, all at release level, and **none
has ever finished**. [run]

| Report (start, commit) | Result |
|---|---|
| 15 Dec 23:26 `d162250c`, 16 Dec 00:48 `25ed2fad` | stopped at the TUI replays |
| 03:50 `b2d2d4df`, 04:40 `cd852866`, 05:26 `edcfb4a7` | stopped at Recipe's end-to-end suites |
| 06:14 `a610875c` | 20 cells passed, then `update` and `update-bridge` failed; stopped after 5.5 hours |
| 15:37 `7a0c92a0` | running while this was written; at 19:20 local time 14 cells had passed and none had failed |

(Report names use UTC.) The timers for a nightly and a weekly run were written
but never installed: there is no timer and no `LevitateOS-gate` worktree on
this machine. [run]

| System | Gate runs | What ever passed, and where the proof is |
|---|---|---|
| LevitateOS | 7 | In the gate: the 20 cells up to `encrypted`. Never in any gate run: `update`, `update-bridge`, the whole machine-state family, the four A/B failure tests, guest-session, suspend-lock, interrupted-change, group-mirror-fallback, busybox-reproducible (19 cells). |
| AcornOS | 0 | 1.0: seven scenarios in November, A/B and mutable, desktop flavour. 1.1: only desktop-boot, release-media, test-install-base. Its desktop install was then found broken. |
| EmberOS | 0 | 1.0: seven scenarios, typed into the notes by hand; `test-installed-boot` failed and it was published anyway. 1.1: install with the server set, first boot, login and runtime passed by hand on 15 December; those records are gone. |
| AcornOCI | 0 | By hand, see above. |

Every publication of 15 December (LevitateOS 1.1, AcornOS 1.1 with AcornOCI,
EmberOS 1.0) used `--allow-unverified` and `--skip-mirror-check`; the signed EmberOS manifest says so itself: "gate:
overridden ... Release-level gate was not run". [run]

Why runs failed. Most stops came from the tests or their surroundings: old TUI
pictures, timeouts under disk load, missing variables for Recipe's suites,
mixed-up file owners, a program list that did not fit. But the tests also found
real product faults: a wrong `fstab` in the copied root, a service that never
finished starting, broken printing, Ginux calling sudo on a doas system, the
EmberOS server set. [run] So the tests earn their cost, and the weak spot is
how sturdy they are and that they run too late.

Time. One LevitateOS release level takes about 8 hours; the longest parts are
the builds (about 45 minutes), the install through the install screen (47–54
and 33), `update` (53) and `update-bridge` (51). [run] With one run at a time
(the gate takes a lock), three systems need about 20 hours per round.
[inferred]

### 1.5 Inside the scenarios

All scenario files were searched for places where one system is skipped, treated
specially or checked less. About half of `mod.rs` and parts of the longest files
(`update_bridge.rs`, `late_update.rs`, `uefi.rs`, `machine_state.rs`) were
searched, not read line by line. The important ones were checked by hand. [code]

| Where | What differs | Verdict |
|---|---|---|
| `install.sh:36` | Default software not checked without a desktop | Hole, EmberOS |
| `update.rs:677`, `finish_update.rs:47-51` | "From serial 1" means "from the old 1.0 tools", and then the update *must* stay unfinished after its first step. EmberOS's serial 1 was made with newer tools and probably finishes in one step. **Then EmberOS's two `update` cells fail although the update works.** | Likely fault in the test [inferred] |
| `update.rs:278-286` | Repairs the published EmberOS 1.0 before installing it | Justified and written in the evidence; it hides nothing new |
| `update.rs:864-868` | Crashed services only on OpenRC | Hole, AcornOS |
| `expect.rs:42-50` | No failure lines for OpenRC | Hole, AcornOS, small |
| `machine_state.rs:609-617` | Network setting saved only where NetworkManager is installed, printer only on systemd. The cells use base installs, which have neither; only `machine-state-1.0` uses a desktop. | Network: tested on LevitateOS and AcornOS once, never on EmberOS. Printer: LevitateOS only |
| `guest_session.rs:144-152` | A permission the system does not know is skipped, and nothing requires a minimum | Hole, small: on AcornOS part of the list may silently not be tested |
| `settings_fallback.rs:217-219` | Own certificate tested only where Fedora's folder exists | Justified for AcornOS, but it passes silently; the evidence does say so |
| `install_guards.rs:96-97` | Windows partition is real NTFS only if the live system can make one | Small |
| `machine_state_update.rs` | The test of two programs adding accounts at once runs only with AcornOS's tools | Small hole on LevitateOS and EmberOS |
| `test-installed-boot.sh:36-41` | sshd: off, can start, can stop. Not: stays on after a reboot, reachable | Enough for desktops, not for a server |
| `channel-trust.rs:826` | The old-updater check says EmberOS "has no published 1.0"; it has one since 15 December | Out of date |
| `mod.rs:514-538` | login, session, guest-session, suspend-lock are skipped on a system without a desktop, with a message | Justified |
| `README.md:3`, `CLAUDE.md:8` in the harness | Speak of LevitateOS and AcornOS only | Out of date |

About ten scenarios of the release level need GitHub or a mirror while they
run, so a bad network night can fail a good release. Those that fetch published
releases keep them in a cache. [code]

## 2. Is it a separate subsystem?

**Half.** The scenarios are in a submodule of their own, the VM control is in a
tool of its own, and one command drives it all. But the parts that decide "may
this be published" are spread over four places and tied to the builder.

### 2.1 Where it lives

| Part | Where | Size | Belongs to the tests? |
|---|---|---|---|
| Matrix and levels | `testing/gate.toml` | 111 lines | yes |
| Gate: runs, reuse, reports, hardware records, timers, publish check | `xtask/src/tasks/gate.rs` | 2,965 lines | yes, but it is seven jobs in one file |
| Scenarios and harness | `testing/install-tests` (submodule) | about 16,000 lines | yes |
| List of scenarios, their titles and inputs; run records | `distro/contract/src/registry.rs`, `runs.rs` (submodule) | 697 + 592 | **the list does not belong there** |
| VM control (libvirt) | `tools/recqemu` | about 700 | a shared tool, good as it is |
| SSH into the guest | `tools/recshuttle` | 254 | good as it is |
| Hardware checklist, machines, ledger | `testing/hardware`, `testing/verification` | small | yes |
| "Tested" list in the release notes | `xtask/src/tasks/release/mod.rs:578` | | a second idea of "tested" |

### 2.2 Where it is tangled

1. **Adding a scenario changes every operating system.** The list of scenarios
   is in `distro/contract`, and the builder counts all of `distro/contract` as
   source of every system (`distro/builder/src/pipeline/sources.rs:36-47`). So
   a new test makes every finished ISO outdated, costs a new build of about 45
   minutes per system, and loses the results so far. The new reuse of builds
   cannot help: `distro/contract` is rightly not on its list of test-only paths
   (`gate.rs:126`). This is the tangle that costs the most. [code; the cost is
   inferred]
2. **Two ideas of "tested".** Publishing trusts the gate report. The release
   notes work out their own list from run folders (`release/mod.rs:578`), or
   take a list typed by hand ("hand-checked"). The two can disagree, and for
   1.1 the hand list was used. [code, run]
3. **Publishing depends on the test crate**: `release/sources.rs:748`,
   `release/withdraw.rs:48` and `trust_path.rs:22` use
   `install_tests::release_cache` to fetch published releases. The TUI check
   uses its terminal reader. Harmless, but these are shared helpers in the
   wrong house. [code]
4. **The harness compiles against the tools it tests** (recab, recpart,
   recstrap, recipe, recboot), mostly for file paths. If such a path is wrong,
   tool and test are wrong together. [code, inferred]
5. **"Has a desktop" means two things**: a graphical system, and "has default
   software". That mix-up is the direct cause of the EmberOS gap. [code]
6. **System names are written into code** in about ten places, among them
   `update.rs:82-84`, `release/sources.rs:54-65`, `check.rs:208-220`,
   `build.rs:111`. A fifth system would need all of them. [code]
7. **Results live in two places**: gate reports in `~/.local/state`, run
   records in each checkout's `.artifacts`, where only the last five are kept
   (`runs.rs:19-21`). That is how EmberOS 1.1's results got lost. And the gate
   keeps the last 14 reports of *all* systems together (`gate.rs:91`, `1975`),
   so a busy week on one system can delete another's passing report before it is
   published. [code]

### 2.3 Where the boundary should be

One sentence: **the tests take finished products and a system definition, and
give back one report; publishing reads only that report.**

- The system definition (`distro/variants/*/distro.toml`) says what a system
  *has*. It knows nothing of tests.
- `testing/` owns the scenarios, their list, the matrix and the records of real
  machines.
- The gate builds through the builder's command and runs scenarios through
  `cargo xtask test`, as it does now.
- `release publish` and the release notes read the gate's report and nothing
  else.

## 3. Do we use a framework now?

**Not an outside one. We have built most of one ourselves, without calling it
that.**

| What a framework does | What we have | State |
|---|---|---|
| Start and control machines | recqemu on libvirt: create, keys, screenshot, kill, firmware memory, disks on top of other disks | good |
| Talk to the guest | SSH, serial console, keyboard through libvirt, terminal replays | good |
| Say what runs where | `gate.toml`, with a check that every cell has its input | good, but hand-kept per system |
| Tests that feed each other | install runs and their disks | good |
| Reuse results | a fingerprint of ISO, inputs and the test's own source | good, rare among existing frameworks |
| Reuse builds when only tests changed | new in `gate-fixes` | new, not yet proven in a run |
| Reports | JSON and Markdown per run, the rerun command per failure | good; no history per test |
| Stop a bad release | `publish_check` | strict, but all or nothing |
| Run on a schedule | timers written | never installed |
| Containers | nothing | missing |

Outside libraries are small general ones: `vt100` and `portable-pty` (reading a
terminal), `ed25519-dalek` (test signatures), `serde`, `tempfile`. No test
framework. [code]

## 4. Can we use an existing framework?

**For all of it: no. For a part: openQA's engine could do one thing we lack,
looking at the screen.**

Checked on 16 December 2026 in the projects' own documents and source. Items
marked * were not confirmed.

| Candidate | State | What it would replace | What it cannot do for us | Cost |
|---|---|---|---|---|
| **openQA** with os-autoinst | very active, rolling, GPL-2.0; made for testing distributions from the ISO | VM start, keyboard, screen, serial, handing disks and firmware memory from test to test, job order, a web page with results | Starts QEMU itself, so not your libvirt session and not in Cockpit. Its libvirt route goes through SSH with user and password. Does not reuse a result because nothing changed.* Knows nothing of our signing rule. Screens are compared with pictures that need upkeep at each look change | Rewrite 44 scenarios in Perl or Python; run a web server, PostgreSQL and workers (a one-container version exists) |
| **tmt** 1.81.0 | active, MIT, Fedora's tool | The matrix, reports, simple checks in a running guest or container | Starts ready-made cloud images over SSH. No installer ISO, firmware memory or screen in its documents | Small for the container, useless for installs |
| **NixOS test driver** | active, MIT | VM control with good key and screen-text functions | Talks to a helper service inside the guest, which our release ISO must not have. Made for systems defined in Nix. (Nix does reuse unchanged results, as we do.) | Very high |
| **avocado-vt** | active, GPL-2.0+ | VM control through libvirt or QEMU | Made to test QEMU and libvirt themselves; brings a large set of tests we do not need. No signing rule, no reuse by input* | High |
| **kola** (Fedora CoreOS) | active, Apache-2.0 | VM start and external tests | Built around CoreOS images and Ignition, which sets up a machine at first boot. Ours do not have it | Very high |
| **LAVA** | active (2026.02) | A farm of real boards, with QEMU too | Needs a server (Apache, PostgreSQL, scheduler) and workers; made for shared labs | Too big for one workstation |
| **labgrid** 26.1 | released today, LGPL-2.1+ | Starting QEMU, serial, SSH, from Python | No libvirt in its QEMU driver, no reading of the screen, no matrix, no reuse. Interesting later for real machines with remote power and serial | Medium, for little gain |
| **mkosi with systemd's tests** | active | Tests in images mkosi built | Our ISO is not one of its images | High |

What stays our own code whichever we choose: VMs in your libvirt session, reuse
of results by input, reuse of builds, installs of old published releases and
the update path, the check before signing, and the parity rule. [inferred] That
is the larger part of `gate.rs` and nearly all the knowledge in the scenarios.

Worth remembering: os-autoinst's engine (`isotovideo`) also runs by itself in a
Podman container, without the web server. If we ever need "does the desktop
look right", that is the piece to try first, for that one job.

Sources: [openQA tests](https://github.com/os-autoinst/openQA/blob/master/docs/WritingTests.md),
[openQA installation](https://github.com/os-autoinst/openQA/blob/master/docs/Installing.md),
[os-autoinst](https://github.com/os-autoinst/os-autoinst),
[its VM settings](https://github.com/os-autoinst/os-autoinst/blob/master/doc/backend_vars.md),
[its libvirt route](https://github.com/os-autoinst/os-autoinst/blob/master/backend/svirt.pm),
[tmt provisioning](https://tmt.readthedocs.io/en/stable/plugins/provision.html),
[NixOS test driver](https://github.com/NixOS/nixpkgs/tree/master/nixos/lib/test-driver),
[avocado-vt](https://github.com/avocado-framework/avocado-vt),
[kola](https://github.com/coreos/coreos-assembler/blob/main/docs/kola.md),
[LAVA](https://lava.readthedocs.io/en/latest/),
[labgrid](https://github.com/labgrid-project/labgrid),
[mkosi](https://github.com/systemd/mkosi).

## 5. Do we need one?

**No. Fix these things instead.** Each problem found, and whether a framework
would solve it:

| Problem | Would a framework solve it? | What does |
|---|---|---|
| EmberOS's server install not tested | No. Someone wrote `distro = [...]` by hand; any matrix allows that | Let the rule follow from the definition |
| AcornOCI not tested | No | One scenario with Podman |
| One switch turns off all checks | No, our own rule | A switch for hardware only |
| EmberOS cannot pass | No | One line in a file, your decision |
| A new test outdates every ISO | No | Move one file |
| No run ever finished | Partly. Most causes were in our own tests and this machine | Short tests first, reuse of builds (both in `gate-fixes`), then real runs |
| Results get lost | openQA keeps them | Keep them in one folder per system |
| `gate.rs` too big | It would be replaced by another system to learn | Split the file |
| Does the desktop *look* right? | Yes, openQA | Not a need today |

A change to an outside framework would cost a rewrite of about 16,000 lines of
scenarios at the moment when not one release test has finished. It would help
with some of these problems and with none of the parity gaps. [inferred] It
would also go against the rule in `AGENTS.md`: "Prefer a small direct change
over a new framework or parallel implementation."

## 6. Can we design one?

**Yes, and it is small, because most of it exists.** It is not a new layer. It
is the current parts with a clear edge and one new rule: *what a system has
decides what is tested.*

### 6.1 The parts

```
distro/variants/<id>/distro.toml     what a system HAS
            |
            v
testing/gate.toml                    what a scenario NEEDS
            |
            v   cells = every scenario whose needs the system meets
xtask gate  -- builds --> products
            -- runs ----> scenarios (VM driver: recqemu | container driver: podman)
            -- writes --> one report per system
            |
            v
release publish, release notes       read the report, nothing else
```

### 6.2 What a system declares

Almost everything can be read from what is already there. No test list in a
system's definition.

| Fact | Read from | LevitateOS | AcornOS | EmberOS | AcornOCI |
|---|---|---|---|---|---|
| `machine` or `container` | an ISO product, or a new `[container]` section | machine | machine | machine | container |
| `graphical` | `profile.desktop` is not `none` | yes | yes | no | no |
| `default-set` | the list of default recipes is not empty | yes | yes | **yes** | no |
| `server` | the default set carries `web-console` and `firewall` | no | no | yes | no |
| `old-1.0` (first release had the old key and a read-only `/etc`) | one new declared line; today the code assumes it from "serial is 1" | yes | yes | no | no |

AcornOCI is made from AcornOS's definition. It gets a `[container]` section
there and shows up in the gate as a system of its own, `acornoci`.

### 6.3 How a cell is written

The matrix stays one readable file. The list of systems goes, the need comes:

```toml
{ scenario = "install", mode = "ab", flavour = "desktop", driver = "ui", needs = ["default-set"] },
{ scenario = "session", mode = "ab", flavour = "desktop", needs = ["graphical"] },
{ scenario = "server-ready", mode = "ab", flavour = "desktop", needs = ["server"] },
{ scenario = "container", needs = ["container"] },

# Leaving one system out is still possible, but only with a reason that gets printed.
{ scenario = "example", mode = "ab", except = { ember = "the reason, in one sentence" } },

[not_in_gate]
loader-refresh = "the reason, in one sentence"
```

`cargo xtask check` (seconds, no build) then refuses:

- `distro = [...]`, because a list hides the reason;
- a scenario that is in no level and not under `[not_in_gate]`;
- an `except` or `[not_in_gate]` entry without a reason.

`cargo xtask gate parity` prints the table of 1.1 from the definitions, with
reasons and the last pass per cell. It is never written by hand again. With
this rule the EmberOS gap could not have existed, and a fifth system gets its
tests by having a definition.

### 6.4 How a scenario is written

As now: one Rust file with one function, which gets the system, its input and a
VM. Two changes:

- The scenario's name, title, input and reach move from `distro/contract` to
  `testing/install-tests`, beside the code. Today a new scenario touches the
  registry (several places), a match in `mod.rs`, the file and the matrix. After
  it: the file, one line that lists it, and the matrix.
- A scenario asks for facts ("has a default set", "graphical"), never for a
  system's name. What really differs per system, such as which program `update`
  installs, goes in the system's definition.

### 6.5 AcornOCI

One scenario, `container`, with rootless Podman on the build machine. It needs
no VM and takes minutes. It starts the image that will be published and checks:
the name in os-release; the account `acorn`, its number and its folders; HTTPS;
install, run and remove a small program; the program still there when the
container is replaced and its volume kept; a read-only container without extra
rights; recmcp answers and lists its tools; nothing in the image that should
not be there (recab, kernel modules).

The gate builds the `container` product in the AcornOS release level, from the
same commit. The gate puts the image in the release folder, not a person.
Publishing refuses an image whose digest is not the one in the report.

### 6.6 Results

- One folder per system, `~/.local/state/levitate-gate/<system>/`, and keep the
  last 14 *per system*.
- A single test run by hand lands there too, marked as such. It never counts
  for publishing, but it is not lost.
- The "tested" list in the release notes comes from the report. The list typed
  by hand goes.
- Reuse stays as it is: same input, same test code, earlier pass counts.

### 6.7 Publishing

- `release publish` needs a finished, passed report for that system, as now.
- `--allow-missing-hardware "<reason>"` excuses the hardware records only. The
  reason goes into the signed manifest and the notes.
- `--allow-unverified` goes away. This is your rule of 15 December, in code.
  (If you want to keep an emergency exit, it can stay for a security fix; then
  the website should show it.)

### 6.8 What it deliberately is not

No plug-ins, no server, no own language for tests, no web page, no numbered
order of tests, no unit tests, nothing that runs on every commit. `AGENTS.md`
forbids most of these and none of the gaps asks for them.

### 6.9 Steps

Every step works alone. "Keeps builds" matters: those steps leave finished ISOs
valid (test-only paths, `gate.rs:126`), the others make them outdated, so they
belong *between* two releases. Writing the code is minutes of agent work per
step; the real cost is the test time in the last column. Sizes are estimates.

| # | Step | Size | Risk | Builds | Proof it works |
|---|---|---|---|---|---|
| 0 | Let LevitateOS 1.2 finish its run. Change nothing. | | | keeps | a first finished report |
| 1 | EmberOS: run the desktop-flavour install, installed-boot and runtime; fix `install.sh:36` to ask "has default software"; correct the "serial 1" assumption in `update`. Install with the tools first; the install screen's replay was never tried on EmberOS as far as I found | about 30 lines | low; will probably show real faults | keeps | about 2–3 hours of EmberOS VM time, with `update` (estimate) |
| 2 | All systems: `test-installed-boot` and `runtime` on the desktop installs too | about 4 lines | low; may find real faults | keeps | about 10 minutes per system |
| 3 | `channel-trust` and `channel-compat-1.0` in the gate | 2 lines | low | keeps | minutes |
| 4 | `--allow-missing-hardware`, drop `--allow-unverified`; EmberOS's machine entry | about 60 lines in `gate.rs`, `publish.rs`, the runbook | low | outdates for the gate's reuse (`publish.rs` is not test-only), so between releases | a dry run of publish |
| 5 | AcornOCI: `container` product in the gate, the `container` scenario, digest check at publish | about 400 lines | medium: first container driver | outdates once (the definition, the registry, the publish code), so between releases | minutes per run |
| 6 | Move the scenario list out of `distro/contract` | about 700 lines moved | medium: many files, no change in behaviour | outdates once, never again after | `cargo check`, one nightly level |
| 7 | `needs`, `except`, `[not_in_gate]`, `gate parity` | about 250 lines | low | keeps | the printed table equals 1.1 |
| 8 | EmberOS `server-ready` scenario | about 150 lines | low | keeps after step 6 | minutes |
| 9 | Results per system; notes read the report | about 150 lines | low | the part in `release/mod.rs` ends reuse, so do it with step 4 | one run |
| 10 | Split `gate.rs` into matrix, run, products, report, publish check, hardware, timers; move `release_cache` and the terminal reader to a shared place | moving only | medium while other work touches the same file | keeps only if the test-only list (it names `gate.rs`) changes with it | `cargo check` |
| 11 | Desktop with encryption; the ESP and loader scenarios; OpenRC failure lines and service check; doas typed for real; printer and network settings on desktop installs | per item | low | keeps | about 1.5 hours per system |

### 6.10 The smallest version worth having

Steps **1, 3, 4, 5 and 7** (with 6 in front of 5, because it makes 5 and every
later scenario cheap). About 800 new lines, 700 moved. After that every system
is tested by what it is, AcornOCI cannot be published untested, and the only
thing that can be excused is hardware.

The rest is worth doing, but nothing breaks without it.

---

# What this audit did not do

- Nothing was built, started or tested, and no file was changed but this one.
- No scenario was run to prove a suspected fault. Those are marked [inferred]
  above; the one to look at first is EmberOS's `update`.
- The published files on the public servers were not downloaded or checked.
- The results of the LevitateOS 1.2 run are only those visible at 19:20 on
  16 December 2026.
