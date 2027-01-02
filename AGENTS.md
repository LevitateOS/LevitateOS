# LevitateOS: the rules

They hold in this repository and in every submodule. A guide in a submodule adds facts about its own code, no rules of its own about working. When two rules
clash, the owner's latest word wins: change the older text, never add a rule beside it.

## What we make

- **LevitateOS, EmberOS and AcornOS are built to be run, maintained and administered by your AI agent.** They differ in what they are (workstation, server, small
  desktop). The person brings the agent; none of our tools calls a model or starts an agent by itself, except recagent, which starts the agent the person chose. AcornOCI is
  something else: a small base image for any container, an AI-native competitor of Alpine's. Recipe, recmcp and recagent are in it, and it repairs itself with the
  person's agent, without asking or telling anybody. It is not a place for an agent to live in. BLOODLOSS is an operating system too, always in capitals.
- The order in which it came (`docs/product-handoff.md`, section 1a): **Recipe**, so that a new version doesn't wait for a human packager; **the OS**, so
  that Recipe could exist; **recab**, because an agent with root will one day break something.
- **Software comes through Recipe**, foreign programs run in Ginux, and recab owns the two roots. Never propose another package manager, store or sandbox (Flatpak,
  Snap, Nix, `dnf` or `apk` for users). What Recipe can't do yet is work on Recipe. Look for a tool of ours before you name one from outside.
- When something of ours fails, repair it. Never offer another system or an older version as the way out.
- **recab:** say first what it is for, that an agent's mistakes can be undone. Only the root filesystem exists twice. `/etc` and home folders are shared, so going
  back doesn't undo those. The way back lasts until the other root is overwritten.
- Read `docs/product-handoff.md` before you change installing, starting, recab, Recipe, the desktop apps or public wording.

## Working

- Fix the cause, in the code that owns it, with the smallest direct change. No paperwork, checklists, approval rounds or frameworks.
- Work in `~/Projects/LevitateOS`, on the one branch each repository has (`master` or `main`, see `.gitmodules`). No other branches, worktrees or clones. Exceptions:
  pull requests to upstream Ginux, and a check that needs a clean tree; delete that tree in the same session.
- Several agents work in this folder. Commit your own files by name: `git commit -s -m "…" -- FILES` (`git add -N FILE` first for a new one), never `git add -A` or a plain
  `git commit`. Look at `git status` first, and leave files somebody is working on.
- Commit and push each finished step, submodules first. A commit here that needs new code of a submodule also carries its pointer.
- Run `cargo xtask check` before you push code. There is no CI on this repository.
- **No unit tests**, under any name; remove one you find. Only `tools/ginux` has them, because upstream does.
- Say honestly what failed and what was never run. Never hide a failure.
- JavaScript and TypeScript are ESM only. The only target is Linux x86_64.

## Testing and building

- **Write all the code first, then test it together.** Between changes, only checks that take seconds. Nobody waits for a build, a machine or CI to get the
  next change in. Say what is unbuilt, and don't propose a build as the next step.
- **Images, kernels and other long builds start only when the owner asks.** Never build an image for a test: use what is already installed, or let the test wait for
  the next image.
- **Tests in a virtual machine run on `infra`, never on this computer** (`.artifacts/infra-vm/README.md`: LevitateOS 1.3, a clean copy at each start). So don't start `cargo xtask test`, `run` or
  `gate run` here. Size a test to the change. Machines run under libvirt, so that the owner sees them in Cockpit.
- One heavy job at a time: `cargo xtask` queues its own, and `cargo xtask queue --limit MINUTES -- COMMAND` queues any other. Don't hold the turn while idle.
- Never wait by looking again and again: one background command, whose end is the message. Every agent and job gets a time limit.
- Kernels that exist are used again. Outputs go in `.artifacts`.

## An image is always the newest

- **An image build first makes everything the newest, by itself:** the RPM or apk packages, every recipe the system can install with its software, and our own programs. What
  can't be fetched or built stops the build and is named. A newer kernel is only reported.
- `cargo xtask build` does that for that one system, commits and pushes it, and builds on the build machine. `--plan` only shows it, `--here` builds on this computer. If it refuses,
  fix what it lists; never go around it. `--without ID REASON` only on the owner's word.
- "Newest" is settled once, at the start. A push or a new package after that stops nothing, so pushing is always fine.
- Don't run `recipe index` between the first image build of a release and its publication: installed systems read what it names. All details: `docs/release-runbook.md`.

## How a change reaches a computer

- **Until 1.4 is out, everything goes into 1.4.** Nothing more is made or published for 1.3. The crossing from 1.3 to 1.4 must work.
- **After that, a change ships as an update of its own program.** It needs a new OS version only when it changes distribution packages, the kernel or the start of the
  computer; adds or removes a part of the system or a file in `/etc`; or can't work on the installed release (`docs/release-engineering.md`).
- Pushed is not delivered: pushed, built, published, installed. Say how far a fix has come.
- Raise a program's version when its behaviour changes. If it needs a newer version of another one, write that in its `UPDATE-NEEDS`.

## Ginux

`tools/ginux` is our fork of Greg Kurtzer's project. Upstream leads: keep its history, tests and conventions, take in its changes, and drop ours when it has the same. Our
fork carries what Recipe needs. No upstream pull request or comment without the owner's go. Never put rules of LevitateOS in its files.

`.hdae/` comes from `gmkurtzer/hdae`; it is current when its `skills/` are the same as upstream's.

<!-- hdae:context-recovery:start -->
## HDAE context recovery

For every task that uses HDAE, and after any context compaction, reset, resume,
or handoff, read `.agents/skills/hdae-development/SKILL.md` completely before
continuing. Then read the skill-directed references and authoritative HDAE
project checkpoint. Do not rely on compacted chat as a substitute.
<!-- hdae:context-recovery:end -->
