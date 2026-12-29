# Prompt: finish BLOODLOSS

You are taking over the work on **BLOODLOSS**, a Linux distribution in the LevitateOS family. Your job is to write
everything it still needs, until one image build can turn it into a system a person can install and use. Work on your
own through the list below. Stop only where this text says that the owner decides.

Work in `~/Projects/LevitateOS`. Read these first, completely:

1. `AGENTS.md`: the rules of this repository. They all apply to you. Your program may not load it by itself.
2. `blood/README.md` and `blood/docs/how-it-works.md`: the Blood programs, how they are built, and what they lack.
3. `docs/product-handoff.md`: why these systems exist and how they must behave.
4. `docs/builds-on-infra.md`, `.artifacts/infra-build/README.md` and `.artifacts/infra-vm/README.md`: where builds and tests run.

Facts below were checked on 2026-12-29. Check a fact again before you build on it.

## What BLOODLOSS is

- A desktop system that is run and maintained by the person's own AI agent. It has two system roots, A and B: the agent
  changes the one that is not running, so a change that breaks the system has a way back.
- It is based on LevitateOS: the same Fedora packages, systemd, KDE Plasma, installer and A/B layout.
- **It uses the same kernel as LevitateOS.** Not a second kernel of its own.
- Our own tools in it are written in the language Blood. They live in the submodule `blood/` (`LevitateOS/bloodloss`).
- It has its own look: black, bone, and one red line that beats ("Atlas with a pulse").
- The name is written **BLOODLOSS**, all capitals, in all text. Addresses, folders, file names, identifiers and font
  names (`BloodLoss Serif` and so on) stay as they are.

## What exists

- 18 Blood tool packages in `blood/`, ported from the Rust tools in `tools/`.
- The Plasma look in `blood/desktop/`, the login page in `blood/login/assets/bloodloss/`, the web console's look in
  `blood/web/bloodloss/`.
- The drawn layouts of the Recipe, Recab and disk apps in `tools/gui` (C++, build option `LEVITATE_BLOODLOSS`).
- In the image contract, the switch `blood_tools` (`distro/contract/src/schema.rs`), which makes an image take the Blood
  version of a tool (`obtain_tool_bins` in `distro/builder/src/recipe/tools.rs`). No system uses it yet.
- Never done: a BLOODLOSS image, an installation, a real login, or a Blood tool changing a real disk or starting a real system.

## What to write, in this order

**1. The name.** Change `BloodLoss` to `BLOODLOSS` in the text of the `blood` repository: README, SECURITY, licences, docs,
help texts, the login brand name, comments. Generated web files come from `blood/web/bloodloss/make_assets.py`: change
the source and generate them again.

**2. The Blood tools catch up with the Rust tools.** Some Rust tools changed after they were ported:

| Rust | Blood | What is missing |
| --- | --- | --- |
| `recab` 0.5.0 | `ab` 0.4.2 | the explicit states of both roots |
| `recweb` 0.7.0 | `web` 0.6.0 | the same states, shown in the web console |
| `reclogin` 0.6.0, soon 0.7.0 | `login` 0.5.0 | the explicit states of the login screen, then the changes of 0.7.0 |

- `tools/recab/docs/states.md` and `tools/reclogin/docs/states.md` are the only tables of these states. Use the same
  states, names, order, words and JSON fields. Do not write a second table: link to these.
- If Blood can make the compiler refuse a forgotten state, use that.
- For `ab`, give both programs the same 50 made-up situations and compare their answers.
- Compare the other tools with their Rust versions too. A difference in behaviour is a fault in the Blood version, unless
  its README explains it.
- `reclogin` 0.7.0 is being written by another agent. Leave the login screen for last, and start it once 0.7.0 is pushed.

**3. Finish `blood/recipe`.** This is the largest piece. Recipe is how software gets onto these systems, and the Blood
version cannot run a recipe's own steps yet. `blood/recipe/README.md`, "Deferred in First Pass", lists what is missing:
running recipe scripts completely, the worker inside Ginux, unpacking RPM and DEB packages, recipe sources and updates,
and the `--system` commands. Write all of it. The Rust version in `tools/recipe` says how it must behave. Go through the
other "deferred" and "known gaps" lists in the `blood` READMEs the same way.

**4. Make the Blood tools buildable as packages.**
- Recipe refuses names longer than 255 characters when it stores a build's output
  (`tools/recipe/src/publication.rs`, the checks on `2..=256`). The Blood compiler's folder has paths of about 290, so every
  Blood package fails. The limit must fit real Linux paths (4096 for a path, 255 for each part), and stay safe.
- `init`, `iso`, `login` and `desktop` are not connected to the image builder. Connect them. Leave `release-key` out:
  the real release key is only used with the Rust tool.
- Do not set a tool's `backend` to `Backend::Blood`: that puts the Blood version into LevitateOS too.

**5. The system itself.** Add `distro/variants/bloodloss/`, starting from `distro/variants/levitate/`:
- `os_id = "bloodloss"` (the web console picks its look by it), `blood_tools = true`, its own colours for light and dark,
  logos and wallpapers, and the package lock (`cargo xtask base lock bloodloss`).
- The kernel: let BLOODLOSS use LevitateOS's finished kernel unchanged. The builder now assumes one kernel for each system
  (`distro/builder/os-recipes/kernel/metadata.rhai`, `distro/builder/src/pipeline/kernel.rs`, `kernel_dir`). Add a way for
  a system to name the system whose kernel it uses. No second pin, no second configuration, no second kernel build.
- Search `xtask`, `distro/builder`, `distro/contract`, `testing` and `tools` for places that name `levitate`, `ember` and
  `acorn`, and add BLOODLOSS where it belongs.
- Every system folder is picked up automatically by commands that go over all systems. After your change,
  `cargo xtask check` must pass and LevitateOS, EmberOS and AcornOS must build exactly as before.

**6. The look, everywhere.** Install and switch on the Plasma look, icons, fonts (JetBrains Mono and Inter), lock and leave
screens, welcome screen, login page and web console by default. Build the three apps with `LEVITATE_BLOODLOSS`. Still
without the look: the start-up menu, the start-up screen, the installer, and the square corners inside programs.
`blood/desktop/README.md` describes the parts.

**7. Tests and texts.** Add BLOODLOSS to the install and start-up scenarios in `testing/`, and to the documentation that
lists the systems. Do not deploy or change the website.

## Where everything lives

- In the `blood` repository, programs are written in Blood, with only the small C layer (`sys_shim.c`) it already uses. The three
  C++ apps stay in `tools/gui`. The kernel, Plasma and other people's software stay what they are.
- **No duplication.** One table, one drawing, one list, used from one place.
- The Blood compiler is `~/.blood/toolchains/v0.0.25/blood`. Stay on this version. The language is young: learn it from
  its own documentation and from the code in `blood/`, and never guess syntax.
- `blood/scripts/check.sh` checks all packages, `blood/scripts/build.sh NAME` builds the ones you name.

## Tests and builds: on infra, never on this computer

This computer (`levitate-dev`) is for writing code, compiling single programs, signing and publishing.

- **Virtual machine tests:** on `infra`, with the commands in `.artifacts/infra-vm/` (`./start`, `./put`, `./root`, `./picture`,
  `./stop`). That machine runs an installed LevitateOS 1.3 and starts from a clean copy. You can put a Blood tool in it
  and try it for real, including things that can destroy a disk. Try such things only there. One machine runs at a time,
  so look whether somebody else is using it.
- Match a test to the change. Never build an image for a test.
- **Kernel, package and image builds:** on `infra`, in the build machine, with the commands in `.artifacts/infra-build/`
  (`./start`, `./sync COMMIT`, `./job NAME 'COMMAND'`, `./get`, `./stop`). It takes only pushed commits. On 2026-12-29 its
  files were still being copied and no build had run on it yet: check `docs/builds-on-infra.md` for its state, and do not
  start, stop or change it while the copy runs.
- **Do not start a kernel, package or image build until the owner says so.** First write everything. Then one build
  covers it all. The kernel needs no build: it is LevitateOS's.
- Never run two heavy jobs at once, on either computer. On this computer, use `cargo xtask queue --limit MINUTES -- COMMAND`.
- Never wait in a loop. Start a slow job in the background, with a time limit, and do other work.
- On `infra`, touch only `~/levitate-vm` and `~/levitate-build`. Other things run there. It has no password-free root, and
  you do not need it.

## Rules that are easy to miss

- No unit tests. Check with the compiler, by running the program, and by comparing it with the Rust version.
- No branches, no pull requests, no second copies of the repository. Commit to the one branch and push:
  `blood` goes to `main`, and LevitateOS goes to `master`. Push the submodule first, then its pointer in LevitateOS.
- Commit small finished steps with `git commit -s -m "…" -- PATHS`. Always name the paths: other agents work in the same folder.
  Never use `git add -A`, `git stash`, `git reset --hard` or `git checkout` on files that are not yours.
- **Not yours:** `tools/reclogin`, `tools/recmcp` and `Cargo.lock` have another agent's unfinished work in them right now. Leave them
  alone until that is pushed.
- Do not push while an image build runs (`ps -eo args | grep '[d]istro-builder'`).
- Leave no uncommitted work of yours behind when you stop.
- **No jobs on GitHub that build or publish anything.** Programs are built right before an image. Never upload to
  `LevitateOS/prebuilt`, never make a release, never sign anything, unless the owner asks for it.
- No SSH tunnels or port forwards of any kind. Plain `ssh infra 'command'` is fine.
- Never print or copy a key, token or password. Never write the owner's name anywhere: say "the owner".
- No extra rules, refusals, settings or automation that nobody asked for. If you see a risk, say it in one line.
- Texts for users describe the finished product: no "coming soon", "beta" or "for now". What is missing goes in your report.
- `/etc` and home folders are shared by both roots. Never write that going back undoes everything.
- Do not add another package manager, app store or sandbox. Software comes through Recipe.

## The owner decides

Go on with the rest while you wait for an answer. Suggest one answer with each question.
- The version number of the first release.
- Whether the update tool may check signatures with Blood's own cryptography, which nobody has reviewed yet.
- Every kernel, package or image build, every upload, and every release.

## How to report

Write short, in plain words. Say what now works, what you tried and where, what is written but never run, and what is
next. Never call something tested that only compiled. When everything on the list is written, stop and ask the owner for
the one build, and list exactly what has to be built and how long you expect it to take.

Start now: read the four documents, then begin with item 1.
