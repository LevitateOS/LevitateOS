# Development Guidelines

Keep development fast. Fix the actual behavior, use judgment, and keep process proportional to the change.

These rules apply to every directory and submodule, recursively, across Git repository boundaries. Nested guides may add domain details but must not reintroduce unit tests or mandatory development bureaucracy, except for the ginux unit-testing exception below.

## Why this exists
**The premise of every system here (the owner, 2026-12-15): these operating systems are built to be run, maintained and administered by your AI.** LevitateOS, EmberOS and AcornOS alike; they differ in what they are (workstation, server, small desktop), not in who runs them. Recipe, recab, Ginux and the other tools are there to give that AI better and safer tools. The person brings the agent and its harness (Claude Code, Codex, OpenCode, Antigravity, any other) and downloads it or installs it with a recipe; we do not supply a harness, and none of our tools calls a model. AcornOCI stands a little apart: a container that is a computer for another agent. A public page, picture or design that can be read without learning this premise has missed the point.

The owner's reasons, in this order (2026-12-15). Keep them in mind for every design choice and every public text; the full version is `docs/product-handoff.md` §1a.
1. **Recipe came first.** On other systems a new version reaches you when a human maintainer has packaged it. The owner wanted the update immediately. With Recipe, your own agent writes or updates the recipe, and you install it.
2. **The OS was made so that Recipe could exist**, as the system whose software comes through it.
3. **recab came from handing the computer to an agent.** The owner lets an LLM manage, control and administer the computer. An agent with root will one day get something wrong. So there are two copies of the system: the agent changes the one you are not using, and if it breaks that one, you go back to the previous one. recab limits the risk of an AI doing the root tasks of an operating system.
- So never explain recab only by its mechanism (two roots, one locked) or as ordinary update safety. Say first what it is for: an agent administers this computer, and its mistakes must be undoable.
- Judge a change to recab by that purpose: would it still bring the owner back after an agent made a mess? Settings in `/etc` and home folders are shared by both copies, so going back to the other copy does not undo a mess there. Never write that it undoes everything.

## Recipe is the product
- Recipe is the star of these systems, not one tool among others. LevitateOS and AcornOS are the systems whose software is acquired, built, installed and updated through Recipe, inside Ginux; recab owns the system image. Everything else in this repository serves that.
- There is no vacancy to fill. Whenever a need amounts to getting, building, installing, updating, removing or isolating software, during the build or for the person using the installed system or its desktop, the answer is Recipe. Never propose, compare against as an option, or add another package manager, app store, bundle format or sandbox for it: no Flatpak, Snap, AppImage, Nix, Homebrew, Discover or other store back-ends, and no dnf or apk workflow for users.
- Where Recipe cannot do the job yet, say exactly what Recipe lacks and extend Recipe (or Ginux, or recab). A gap in Recipe is work on Recipe, never a reason to bring in a substitute.
- The same holds for the other tools here (ginux, recab, recstrap, recpart, recinit, the TUIs): before naming an outside tool for a job, check whether one of ours owns it.

## How a rec* fix reaches a computer
- Pushed is not delivered. A fix to a rec* tool goes: pushed, built into `LevitateOS/prebuilt`, published (by itself with `cargo xtask release app-update`, or in a system release), installed by the person. Only our own builds read `LevitateOS/prebuilt`; installed systems read the signed release channel. So `recupdate check` can say "up to date" while a newer tool is already built. When you report a fix, say which of these steps it has reached.
- Raise a rec* tool's version when a change to its behavior is going to be shipped. With the same number, neither the person nor their agent can tell whether a computer has the fix.
- Each rec* tool updates by itself between releases (the owner, 2026-12-22; `docs/release-engineering.md` section 8, item 8). An update carries the tool's programs only: when a change also adds or changes a service file, a setting or another file of the system, it needs a system release, and the publisher refuses it. When a tool needs a newer version of another, write that in `UPDATE-NEEDS` in its folder. Never make an installed system take a tool from `LevitateOS/prebuilt` without the signed channel naming it.

## Working style
- ginux (`tools/ginux` and all of its branches and worktrees) is Greg Kurtzer's external upstream project (`gmkurtzer/ginux`); `LevitateOS/ginux:main` is our maintained delivery repository as authorized on 2026-11-08. Upstream Ginux leads: retain its history, reconcile incoming upstream changes, and replace or drop our changes when upstream provides the behavior. Keep Recipe-required changes available in our repository while upstream takes its own direction. No upstream PRs or comments are authorized by this delivery decision. Respect upstream ownership, conventions, existing tests, and CI coverage. Keep LevitateOS-specific policies and exceptions in this superproject's instructions; do not put them in ginux files, commits, or pull requests. Do not remove upstream tests or weaken validation to impose LevitateOS workspace rules.
- Act on authorized work without repeated permission requests, plans, audits, checklists, decision matrices, or approval gates.
- Bureaucracy is prohibited: do not introduce mandatory paperwork, review ceremonies, coverage targets, or process-only blockers.
- Use the existing owner of a behavior. Prefer a small direct change over a new framework or parallel implementation.
- Preserve unrelated edits. Do not commit secrets, caches, or generated junk.
- No branches. Every repository, the superproject and each submodule, has exactly one branch: `master` or `main`, as `.gitmodules` names it. Do not create, push, check out or rename any other branch, for features, experiments, pull requests, agents or anything else; there are no pull-request or review-branch workflows. Commit and push straight to that branch. Work that is not ready stays uncommitted. The one exception is `tools/ginux`: contributions to the upstream project go as pull requests from branches of our fork, as upstream requires.
- Work in the canonical folder, `~/Projects/LevitateOS`. No worktrees and no second clones: the owner starts every session in the canonical folder, so work that sits elsewhere is invisible there and gets built a second time. The one reason for a worktree is a running build that must not be disturbed, or a check that needs a clean tree. Then tell the owner, push everything from it, and delete it in the same session. Work that is only in a worktree is not done. Worktrees for upstream pull requests of `tools/ginux` are allowed, and are deleted when the pull request is merged or closed.
- A submodule checkout ahead of the superproject pin is normal while nothing in the superproject needs the newer code. A superproject commit that uses new code from a submodule (xtask calling a new builder command, say) must carry that submodule's pointer: push the submodule first, then include its path in the same commit's pathspec. Local checks cannot catch a missing pointer, because cargo builds the checked-out submodule: before pushing such a commit, run `cargo xtask check` in a clean worktree at the pins (`git submodule update --init`), and delete that worktree right after. The gate builds from the pins and refuses a submodule that is not the tip of its remote.
- Commit early and often. Commit each coherent, working step as it lands rather than batching a session's work into one large commit at the end.
- Never leave a dirty tree. Commit and push every completed change before finishing a turn (committing and pushing changed submodules first, then the superproject pointer if needed). Do not stop with uncommitted edits sitting in the working tree waiting for permission to commit.

## Validation
- Exception: the ginux repository (`tools/ginux`, including its branches and worktrees) permits unit tests, assertion-based unit doctests, their runners, and unit-test CI coverage. Preserve its existing tests and coverage; add or update focused tests when useful. The following unit-test prohibition and removal requirement do not apply to ginux.
- Unit testing, including assertion-based unit doctests, is prohibited. Do not add, retain, run, require, or replace unit tests with renamed equivalents, snapshots of isolated helpers, or mock-only unit suites.
- Remove unit tests and their runners rather than marking them ignored or reporting them as passing.
- Use compilation, typechecking, and focused integration, CLI, boot, install, or runtime checks when they help establish the changed behavior. Choose checks appropriate to the work; do not run a full suite for every edit or commit.
- Do not build after each change. Rootfs, ISO and kernel builds and VM scenario runs take hours, and the next change invalidates them. A change to a declaration (a package list, a capability, a pin, a kconfig line, a recipe, docs) is done when it is edited and committed: make it, check it by reading and with checks that take seconds, commit it, say it is unbuilt, and take the next request. Start a build or a scenario run only when the user asks for one; it then covers every change since the last build. Never make the user wait on a build to get the next change in.
- Why, and what it covers (the owner, 2026-11-16): the rule is not against verifying. It is against **waiting between changes**. Verifying after every change (a build, a scenario, a test run) made the work take days: change, wait, change, wait. The order is: write **all** the planned code first, with no wait in between; when everything is implemented, the ban is lifted, and all of it is verified together by running it, and what that shows is fixed. Until then nothing that makes the user wait counts as a check. Do not start a workflow run (`gh workflow run`, a re-run, a publishing job) to confirm a fix, and do not offer one as the next step. A proof run on another machine is the same wait.
- There is no CI on pushes to the superproject (removed by the owner, 2026-12-20: releases never went through it, it was red for days without anybody reading it, and agents waited on it). Releases are verified by the local gate (`cargo xtask gate run`): the quick checks (`cargo xtask check`, `cargo xtask check tui`, `cargo deny`, recmcp's MCP conformance tests), the Recipe e2e, the products and the scenarios of `testing/gate.toml`. Run `cargo xtask check` before pushing. The reusable workflows in `.github/workflows` stay for the submodules' own CI.
- No mandatory build, lint, test, or policy-audit pipeline on local commits. Keep those commands available explicitly.
- Report failures and unverified behavior honestly. Fix causes; do not fabricate success, suppress failures, or silently substitute outputs.

## Build and runtime
- The supported execution target is native Linux x86_64. Work on additional CPU architectures is deferred indefinitely and must not be added as a requirement or delivery blocker for Recipe, recab, or the distros unless the user explicitly changes this scope.
- Filesystem iteration uses the `test-install-base` product. Named integration/e2e scenarios run independently against existing artifacts; do not reintroduce numbered composition, numeric aliases, or ordered test gates.
- Before changing installer UX, recab, Recipe, the desktop apps, Acorn/Levitate installation and boot behavior, or public wording about the OSes, read `docs/product-handoff.md`. It records the settled product design, the work order (upstream Ginux first), and the known defects.
- Long builds (OS image/EROFS/ISO builds, kernel compiles, full workspace builds, image rebuilds, anything expected to run for many minutes) only on the user's explicit permission: never start one on a whim or merely because it is the next step. Name the build and wait for the user to say they want it built.
- Builds happen at exactly two moments: (1) when **all** planned work is ready and the accumulated changes are built together, or (2) when the user says to build. **Never in between, and never just to test on a whim.** Do not write builds into plans, work orders, or handoffs as intermediate verification steps: “fix, then rebuild and retest” is not an allowed plan shape. A change is verified by reading, by checks that take seconds, and by installing into an existing environment where one can take it; the build at the end covers everything since the last build.
- Never plan long rebuilds as the way to prove or deliver a change when it can be installed into an existing environment instead (running VMs, installed systems, staged trees already on the machine). Install into the existing environment first; a rebuild belongs in a plan only when no existing environment can take the change.
- Recipes own source/package facts and acquisition/build/install behavior. Rust/TOML owns orchestration, output locations, and contracts. Normal public recipes run without required defines.
- Build payload through its producers. Keep build commands explicit; scenario commands consume existing artifacts.
- Use `.artifacts` for current outputs and tooling.
- Every VM runs under libvirt: scenarios and `cargo xtask run` boot transient domains on the user session (`qemu:///session`), named `<distro>-<scenario>`, so they can be watched and managed in Cockpit (Virtual Machines). Do not start QEMU directly. Test LevitateOS and AcornOS both this way: `cargo xtask test all levitate` and `cargo xtask test all acorn`, plus `cargo xtask test other-root <distro>` for each.
- No image build starts while anything is out of date. `cargo xtask build` (ISOs, erofs, container) refuses and lists what: recipes pinning old prebuilts, uncommitted changes, a superproject or submodule that is not the tip of its remote (a HEAD at a tag skips the tip comparisons, to rebuild a release). Fix the list; never work around it (no direct distro-builder call).
- Reuse existing kernel artifacts during ordinary development. Rebuild kernels explicitly with `cargo xtask build kernel <distro>` (or `--all`).
- Keep runtime checks that prevent invalid artifacts or destructive operations. Fail with useful errors.
- For releases, produce reproducible artifacts and validate declared products, provenance, and relevant integration/e2e behavior. Development convenience is not release evidence.

## Code ownership
- Active work lives in `distro/*` (builder, contract, variants), `gui`, `testing/*`, `tools/*`, `tui`, and `xtask`.
- Keep JavaScript/TypeScript ESM-only.
- Run workflows through `cargo xtask` (`cargo xtask --help` lists them; `just` has short aliases). Direct commands are fine.
- When asked to commit everything, commit and push changed submodules first, then the superproject pointers.

- `.hdae` upstream: the installed copy in `.hdae/` (and the one in `tools/ginux/.hdae/`) comes from Greg Kurtzer's [`gmkurtzer/hdae`](https://github.com/gmkurtzer/hdae) (`https://github.com/gmkurtzer/hdae.git@main`, the same owner as upstream ginux). The installed version and skills digest are recorded in `.hdae/VERSION` and `.hdae/manifest`. To check whether we need an update, compare that repository's `skills/` tree against `.hdae/skills/` — identical means current (verified 2026-11-15: upstream `main` `12d1a33`, version `0.1.1`, identical).

<!-- hdae:context-recovery:start -->
## HDAE context recovery

For every task that uses HDAE, and after any context compaction, reset, resume,
or handoff, read `.agents/skills/hdae-development/SKILL.md` completely before
continuing. Then read the skill-directed references and authoritative HDAE
project checkpoint. Do not rely on compacted chat as a substitute.
<!-- hdae:context-recovery:end -->
