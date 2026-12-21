# Root idea audit

Judges whether the central ideas are good, not whether the parts are well built. Findings only:
nothing here is a decision or a task until the owner says so.

## LevitateOS — the marked AI, root, and recab as the safety net

- **Verdict:** Good idea
- **In one sentence:** Giving the person's AI a system-issued mark and root inside that mark, with recab's two roots and a sealed log/kill switch around it, is a coherent way to get passwordless AI administration with system-level undo and visible oversight — provided it is stated as a tripwire, not a wall, and the old recmcp question-as-consent machinery is not kept as the safety.
- **Decision:** Open
- **Audited:** 2026-12-21, at `a7f1819e`
- **Covers:** LevitateOS whole product; shared tools (`recab`, `recupdate`, `recmcp`, `Recipe`, `recinit`) as they serve LevitateOS. EmberOS and AcornOS are not judged separately here; AcornOCI is out of scope.
- **Read:** `README.md`, `docs/product-handoff.md` §1a/§2.2/§3/§5.5, `docs/ai-accounts.md`, `tools/recab/REQUIREMENTS.md`, `docs/production-readiness-audit-emberos-2026-12-21-adjudication.md` and backlog, `docs/release-engineering.md`, `docs/desktop.md`; git history and churn; no build, boot, root test or private-key read.

### The real problem
A person wants their AI to administer their computer as they would — install and update software, manage services and settings, and handle other accounts — without a human password prompt every time, while keeping mistakes undoable and oversight visible.

### The root idea
To let the person's AI administer the computer without password friction while limiting damage, the system marks the AI's processes when it starts them (a root-owned cgroup), lets them use root only inside that mark through sudo's PAM check, and relies on recab's two roots, a sealed log, notices and a kill switch for safety and oversight.

### Trace
1. **Marked cgroup + root launcher** → exists to distinguish the AI from other programs of the same account so sudo can skip the password only for it. *Choice*, because the same account is otherwise indistinguishable; `docs/ai-accounts.md` §2–§4. The design itself admits a same-account program can request a mark and that this is “as safe as the sudo password is today, and loud” (§9).
2. **`pam_exec` check in sudo** → exists because root work must work without a prompt inside the mark. *Consequence* of the mark choice; `docs/ai-accounts.md` §4.
3. **recab A/B locked/unlocked roots and trial boot** → exists because an AI with root will get something wrong; the owner's premise is “if the agent fucked up in one then we can go back to the previous one” (`docs/product-handoff.md` §1a; `tools/recab/REQUIREMENTS.md` REQ-1–REQ-6). *Choice* for the safety mechanism; the need — mistakes must be recoverable — is real.
4. **Shared `/etc`, `/var` and home folders** → exist because the person's settings and data must survive a root swap. *Consequence* of A/B + shared person; this is also the documented edge of recab's net (`docs/product-handoff.md` §1a; `docs/ai-accounts.md` §8).
5. **Current recmcp grant/helper/question/approval path** → exists because the previous implementation treated a chat question as the consent boundary. *Choice*, now reversed: `docs/ai-accounts.md` §1 says “a question in the chat was never the safety”, and §4 says recmcp is no longer the door to root. It is machinery for a rejected idea.
6. **Sealed journal, notices and kill switch** → exist because a root agent can hide or abuse its actions; they make marks loud and revocable. *Choice* for the tripwire layer; the need — oversight and stopping power — is real (`docs/ai-accounts.md` §5, §8).
7. **Shared-settings overlay and settings restore** → exist because the booted A/B root is read-only and settings must still be writable. *Consequence* of the locked-booted-root choice; `tools/recab/REQUIREMENTS.md` REQ-1, REQ-8.

Kinds considered: **Guarding or explaining** fits — prompts, marks, notices and kill switches guard a risky root delegation; the design removes the password prompt and adds mark/notice/kill switch. **Built instead of bought** does not fit — it uses Linux cgroups, sudo/PAM and journald. **Wrong person or place** does not fit — the owner explicitly chose AI-as-the-person over an AI account of its own (§9). **Wrong mechanism** is partly true only if the mark is sold as a security wall; the design states it is a tripwire.

Rejected as the root: **“Give the AI its own account”** — the strongest candidate of a different kind, because it is a real wall, but the owner rejected it because the AI must remain the person for their files, desktop and projects (`docs/ai-accounts.md` §9). Also rejected: **“ask the person before each change”** — friction the owner rejects, and it does not stop a steered same-account program; **“no root / fixed capabilities”** — cannot do full administration and fixed lists were rejected.

### Machines
| Machine | What it is for | Fact that supports it (source) | Needed? |
|---|---|---|---|
| Root launcher + marked cgroup + `pam_exec` sudo check | Passwordless root only for marked AI processes | `docs/ai-accounts.md` §3–§4; design review §11; not built/tested with root | Yes — the core mechanism |
| recab A/B locked/unlocked roots, trial boot, `started`, held-back | Undo system mistakes and boot failures | `docs/product-handoff.md` §1a/§2.2; `tools/recab/REQUIREMENTS.md` REQ-1–REQ-6 | Yes — the safety net |
| Shared `/etc` overlay, `/var`, homes | Keep the person's settings and data across roots | `docs/product-handoff.md` §1a; `docs/ai-accounts.md` §8 | Yes — with the documented edge that rollback does not undo them |
| Sealed journal, notices, kill switch | Make marks loud, visible and stoppable | `docs/ai-accounts.md` §5, §8, §11 holes 5–7 | Yes — tripwire layer |
| recmcp grant, root-helper, chat question, approval digests | Current door to root and consent ceremony | `docs/ai-accounts.md` §1, §4; Ember audit M-04/MCP-1 | No/smaller — implements the rejected “question is the safety” idea |
| recmcp as typed, recab-aware interface | Convenience for Recipe/recab/recupdate/recboot | `docs/ai-accounts.md` §4 | Yes, as a tool — not as the root door |

### Why it holds up, or doesn't
- **Best case:** The person gets frictionless administration by an AI that is still themselves for files and desktop; root work is marked and logged; recab gives a real undo for system changes; the kill switch and notices make abuse or mistakes visible; the owner has explicitly accepted that this is a tripwire against same-account malware, not a wall.
- **Confirmed:** The premise is the owner's (`docs/product-handoff.md` §1a); the marked-cgroup design and its review are written in `docs/ai-accounts.md`; the current shipped code instead uses per-UID recmcp grants (`tools/recmcp/src/grant.rs:640-669`, `helper.rs:15-20,492-503`); recab has the A/B contract and the shared-state edges (`tools/recab/REQUIREMENTS.md`; `docs/ai-accounts.md` §8); the mark design is not built and its root tests are still open (§10).
- **Inferred:** That the cgroup/PAM mark can be made to work with sudo-rs, kill switch and polkit; that the owner continues to accept the tripwire level after the open holes in §11 are fixed.

### Alternatives
| Option | Cost | Gives up |
|---|---|---|
| Passwordless sudo for the whole account | Any program of the person silently gets root; no mark/notice/kill-switch scope | The mark and its oversight |
| Separate account for each AI (the wall) | AI is no longer the person for files/desktop/projects; separate sign-in and home | AI-as-the-person; owner rejected |
| Ask the person before each change | Password friction every time; blocks 3am events; does not stop a steered same-account program | Frictionless automation; not a real boundary |
| VM/container for the AI | Strong isolation | The person's desktop, files and full administration |
| Rootless / fixed capability lists | Safer, but cannot do full administration; fixed lists rejected | Full administration |

Pick: **marked AI + sudo PAM + recab A/B + sealed log/kill switch**, because it meets the owner's stated goal and accepted tripwire scope with fewer walls than the alternatives; remove the recmcp grant/question ceremony rather than hardening it.

### What disappears, and what stays
- **Stays:** the mark launcher and cgroup, sudo PAM check, recab A/B and shared settings layer, sealed log, notices, kill switch, and recmcp as a typed recab-aware tool.
- **Disappears (if the mark design is built):** the recmcp grant/helper/question/approval root door, its per-UID sudoers rule, and the tests/docs that treat a chat answer as the security boundary. The Ember audit’s M-04/MCP-1 fixes should not be hardened as if that were the final design.
- **Unneeded under this idea:** per-change approval machinery and fixed command lists as the safety mechanism; recab is the undo, marks/log/kill switch are the visibility and stop.

### Next step
- **Do first:** test the mark mechanism with root on infra: the `pam_exec` cgroup check in sudo-rs, sudo records, `pam_systemd` scope, kill switch, and a same-account program requesting a mark (`docs/ai-accounts.md` §10–§11).
- **Right either way:** document recab's shared-`/etc`/`/var`/home edges plainly; keep recab A/B as the safety net; stop expanding the old recmcp consent machinery.
- **This audit is wrong if:** root tests show the mark cannot be made sound without a wall, or the owner rejects the tripwire scope and chooses a per-AI account.

### Harm happening now
No incident observed. The shipped system still uses the per-UID recmcp grant/root-helper and chat-question path whose safety is unenforceable (Ember audit M-04/MCP-1); the marked design is not built; recab does not undo shared `/etc`, `/var` or home changes.

### What changed since the last audit
None — first root-idea audit. `docs/ai-accounts.md` (2026-12-21) is the owner's newer marked-cgroup design, not yet implemented; the current recmcp grant path is the older implementation it supersedes.

## LevitateOS — mutable as a first-class parallel install and update mode

- **Verdict:** Good idea once
- **In one sentence:** A single-root mutable install was a sensible escape hatch when A/B roots were fixed at 20 GiB and did not fit the supported minimum disk; with roots now defaulting to 12 GiB and shrinking to 8 GiB on a 32 GB minimum, that condition is gone, and mutable remains a second update path that gives up the product's own recab safety net.
- **Decision:** Open
- **Audited:** 2026-12-21, at `a7f1819e`
- **Covers:** LevitateOS install and update modes; shared `recupdate`/Updater/Recipe/recab mutable branches as they serve LevitateOS. AcornOCI is not judged (it is a one-root container by design).
- **Read:** `docs/product-handoff.md` §2.2/§2.10/§5.5, `docs/release-engineering.md` §6/§8, `docs/support-policy.md`, `docs/website/src/releases/levitateos-1.2.json`, `docs/production-readiness-designs/09-recipe-root-safety.md`, `15-mutable-updates-and-updater.md`, `24-recab-contract-and-testing-hooks.md`, Ember audit adjudication/backlog; git history and churn; no build/boot/VM.

### The real problem
A person wants to install and keep their computer updated on the smallest supported disk, and sometimes wants a simple single-root system without a second copy of the operating system.

### The root idea
To support single-root installations alongside A/B, the system offers mutable mode as a first-class layout with its own update path (`recupdate apply` and the Updater app), its own Recipe/recab branches, documentation, tests and gate cells.

### Trace
1. **A/B roots originally fixed at 20 GiB each** → made A/B exceed small disks and the minimum supported disk. *Choice*; `docs/website/src/releases/levitateos-1.2.json:18` records the change to 12 GiB default, 8 GiB minimum and a 32 GB minimum disk.
2. **Mutable install mode and one-root layout** → existed to fit small disks / users wanting one root. *Choice*; `docs/product-handoff.md` §2.2, §5.5; `docs/production-readiness-designs/09-recipe-root-safety.md:125` says “A mutable root is the user's choice not to have it.”
3. **`recupdate apply` + mutable boot step + Updater app** → exists because recab's A/B commands refuse on mutable and mutable needs its own update path. *Consequence* of keeping mutable first-class; `docs/product-handoff.md:69,132`; `docs/release-engineering.md:203-228`.
4. **Mutable branches in Recipe, recab, recboot, installer, docs, tests and gate** → exist because every tool must handle both layouts. *Consequence*; `docs/product-handoff.md` §2.2/§5.5.
5. **No trial boot, no rollback, no second root** → an accepted fact of mutable, not a bug: `docs/release-engineering.md:218` says “mutable system has no second root to fall back to. That is what choosing mutable means.” *Choice* that directly conflicts with the product's stated AI safety net.
6. **Mutable safety gaps found by the Ember audit** (no trial boot, untested power loss, no disk preflight, encrypted mutable untested, setuid window) → consequences of doing an in-place update on the running root without a fallback. *Consequence* of the root idea.

Kinds considered: **Too general / Split or copied** fits — one product split into two install/update modes, with the second mode duplicating release engineering and tests; **Good idea once** fits because the disk-size condition changed; **Wrong mechanism** partly fits — in-place update with no fallback is the weakest mechanism for the product's own AI-with-root safety premise. **Serves no purpose here** may fit if no real user need for mutable remains, but the owner explicitly made it first-class on 2026-12-14, so that is a decision to revisit, not an assumption.

Rejected as the root: **recupdate/Updater bugs** (defects inside mutable), **A/B bugs** (defects inside the primary mode), **Recipe base updates** (needed for A/B too). The root is keeping mutable as a first-class parallel mode after its original disk-size condition disappeared.

### Machines
| Machine | What it is for | Fact that supports it (source) | Needed? |
|---|---|---|---|
| Mutable install mode and one-root layout (`disk-plan`, `recpart`, `recstrap`) | Install one root when A/B did not fit | `docs/product-handoff.md` §2.2/§5.5; `distro/contract` InstallMode | Smaller — only if a real single-root need remains |
| `recupdate apply`, mutable boot step, `after-update` recovery | Update a running single root | `docs/release-engineering.md:203-228`; `tools/recupdate` | No if A/B is the only mode |
| Updater GUI (`tools/gui`, mutable-only launcher) | Graphical mutable update | `docs/product-handoff.md:69,132`; `docs/release-engineering.md:222-228` | No if A/B is the only mode |
| Mutable branches in Recipe (`apply-release` to `/`, journal recovery, repair-modes) | Write system changes into the running root | `docs/release-engineering.md`; Ember audit UPD-1–UPD-6 | Smaller/no if mutable is dropped |
| recab in base on mutable (refuses A/B) | Let updates replace recab on every install | `docs/product-handoff.md` §5.5 | Needed for A/B updates; on mutable it is an inert binary |
| Mutable docs, limits, gate cells, test scenarios | Promise first-class support and verify it | `docs/support-policy.md`; `testing/gate.toml` | No if mutable is dropped |
| A/B mode, recab, recupdate check/fetch/notify | Primary install and update path | `docs/product-handoff.md` §2.2; `tools/recab/REQUIREMENTS.md` | Yes — stays |

### Why it holds up, or doesn't
- **Best case:** Some users genuinely want one root (simpler standard Linux layout, less disk use, no second copy); keeping it first-class gives them the same release channel and a documented warning that there is no rollback; the owner explicitly settled it on 2026-12-14.
- **Confirmed:** A/B roots now fit the minimum disk: 12 GiB default, 8 GiB minimum, at least 8 GiB `/var`, 32 GB minimum disk (`docs/website/src/releases/levitateos-1.2.json:18`); mutable has no second root or rollback (`docs/release-engineering.md:218`); mutable is first-class by owner decision (`docs/product-handoff.md:69,132,213-227`); Ember audit found mutable update safety gaps (UPD-1/2/3/4/6); mutable branches exist across Recipe, recab, recboot, installer, docs and tests.
- **Inferred:** That no supported use case still requires mutable now that A/B fits 32 GB; the owner may still want it for non-disk reasons.

### Alternatives
| Option | Cost | Gives up |
|---|---|---|
| A/B only | Two roots (8 GiB min each) and slightly more install disk; remove mutable update path | Single-root simplicity; mutable-specific users; needs owner decision |
| Keep mutable as an explicit advanced mode without first-class safety/update promises | Still needs some update path and docs/tests; less investment | First-class mutable; owner decision |
| Single root with snapshots/subvolumes (btrfs/LVM) | New filesystem/storage design and complexity | ext4 simplicity; not needed if A/B fits |
| Use AcornOCI/container for single-root workloads | No boot/desktop as a normal OS | General desktop/server use |
| Status quo (mutable first-class) | Duplicate update path, mutable safety gaps, tests/docs/gate burden | Product's recab safety net for mutable users |

Pick: **A/B only**, because it meets the disk-size need on the 32 GB minimum and restores the safety net for every install; if the owner has a non-disk reason for mutable, keep it only as an explicit advanced mode and fix its trial boot, power-loss and disk-preflight gaps instead of treating it as first-class.

### What disappears, and what stays
- **Stays:** A/B install/update, recab and its contract, `recupdate` check/fetch/notify, Recipe base updates, release channel and docs.
- **Disappears (if A/B only):** mutable install layout and mode branches, `recupdate apply`/mutable boot recovery, the Updater GUI, mutable-only tests/gate cells/docs/limits, and the inert recab binary on mutable.
- **Unneeded under this idea:** the second full update path and mutable safety promises that cannot include recab rollback.

### Next step
- **Do first:** verify that A/B fits the minimum supported 32 GB disk with measured base/var/ESP usage, and ask the owner whether any real user need remains for mutable beyond disk size.
- **Right either way:** if mutable stays, fix its trial boot, power-loss recovery and disk-space preflight; if it goes, remove its update path rather than leaving a half-supported mode.
- **This audit is wrong if:** a real supported use case (disk size, VM template, user requirement) still needs mutable, or the owner reaffirms first-class mutable as a product requirement; then keep it and fix its safety gaps.

### Harm happening now
No incident observed. Mutable updates lack a trial boot and rollback, power-loss recovery is untested beyond a `jq` install, and there is no disk-space preflight (Ember audit UPD-1–UPD-6); a user choosing mutable gives up recab's safety net while the product is premised on recab protecting an AI with root.

### What changed since the last audit
None — first root-idea audit. Since the 1.2 root-sizing change (8 GiB minimum, 32 GB minimum disk), the original disk-size condition for mutable is gone.

## LevitateOS — hand-replaying package effects instead of running the package manager in the build

- **Verdict:** Bad idea
- **In one sentence:** Building the rootfs by unpacking RPM/APK payloads and hand-replaying selected package script effects in Rhai, instead of running the locked package set through the upstream package manager in a build sandbox and then removing the package manager from the shipped root, recreates a package manager badly and keeps producing missed-effect bugs.
- **Decision:** Open
- **Audited:** 2026-12-21, at `a7f1819e`
- **Covers:** LevitateOS base rootfs build and the shared RPM package-effect builder (`distro/builder/os-recipes/rpm-effects.rhai`); the same idea in the Alpine builder is noted but AcornOS is not separately judged. Kernel, installer, Recipe, recab, updates and source/licence collection are out of scope except where they depend on this build step.
- **Read:** `README.md`, `docs/product-handoff.md` §2.10/§4, `distro/builder/os-recipes/rpm-effects.rhai` (516 lines), `alpine-apk-package-effects.rhai` (375 lines), Ember audit adjudication/backlog (package effects, signatures, installed-boot findings), `docs/release-engineering.md`, `docs/production-readiness-audit-levitateos-2026-12-13.md`, `docs/recipe-sources.md`, git history; no build/boot/VM.

### The real problem
The OS must be independent and use the Fedora 45 package set as its parts supplier, with the installed system carrying no upstream package manager, while every package's install-time configuration still actually happens and package contents can be verified.

### The root idea
To build an independent OS from Fedora packages without running `dnf`, the builder unpacks RPM payloads and hand-replays selected package script effects in Rhai (`rpm-effects.rhai` and its Alpine sibling) instead of running the package manager in a build-only sandbox.

### Trace
1. **Use Fedora 45 RPMs as the userland** → need to avoid reimplementing thousands of packages; *Need/Choice* (`README.md` §1; `docs/product-handoff.md` §2.10).
2. **Never run `dnf` or `apk`, here or on an installed system** → an owner rule (`docs/product-handoff.md` §2.10; `README.md` §1) intended to keep the OS independent and free of upstream package management. *Choice*, not a physical need; running `dnf` only in the build sandbox and stripping it from the shipped root would still satisfy the installed-system rule.
3. **Unpack RPM/APK payloads in the builder and replay selected effects in Rhai** → *Consequence* of step 2. `rpm-effects.rhai` is 516 lines with `pam_stack`, `sshd_hardening`, `crypto_policies`, `hardware_database`, `locale_archive`, `audit_rules`, `ca_trust`, `sysusers`, `runtime_links`, `presets` and more; `alpine-apk-package-effects.rhai` is another 375 lines.
4. **Missed script effects patched one by one** → *Consequence*: the Levitate and Ember audits repeatedly found effects the hand replay missed — PAM lockout/quality and SSH hardening, audit rules, CA trust extraction, hwdb, locale archive, sysusers duplicate IDs, dropped presets, `/etc/system-release`, dracut residue, package signatures skipped, `/var/run` links, service presets. Each fix adds more Rhai to replay more of what the package manager already does.
5. **Package signature checks skipped; SHA-256 pins and locks are the only authenticity check** → *Consequence* of unpacking payloads without the package manager's verification path; Ember audit RECIPE-3/P-03.
6. **Source and licence collection scans the RPMs separately** → *Consequence* that remains useful regardless; this is not a reason for hand-replay.

Kinds considered: **Built instead of bought** and **Wrong mechanism** fit — the build reimplements package installation effects in Rhai instead of using the package manager's own scriptlet execution in a sandbox. **Wrong problem** does not fit — using upstream packages is the chosen product route. **Guarding or explaining** does not fit. **Too general** does not fit — the base package set is real.

Rejected as the root: **“Recipe is the only package manager”** (the product premise; this audit does not propose shipping dnf/apk), **“use Fedora packages”** (the chosen parts route), **“build our own kernel/installer”** (separate choices). The root is the build-time refusal to run the package manager, which forces the hand replay.

### Machines
| Machine | What it is for | Fact that supports it (source) | Needed? |
|---|---|---|---|
| `rpm-effects.rhai` (516 lines): PAM, SSH, audit, CA trust, crypto policies, hwdb, locale archive, sysusers, runtime links, presets | Replay Fedora RPM scriptlets without dnf | `distro/builder/os-recipes/rpm-effects.rhai:112,156,214,241,260,277,321,455`; recurring fixes in audits | No/smaller if dnf runs in the build sandbox |
| `alpine-apk-package-effects.rhai` (375 lines) | Replay Alpine APK scriptlets without apk | `distro/builder/os-recipes/alpine-apk-package-effects.rhai` | Same for AcornOS (not judged) |
| Base/desktop/apps locks, mirror, SHA-256 pins | Select and verify package files | `distro/builder/os-recipes/sources/*-lock.rhai`; mirror | Yes — stays |
| Package signature verification | Verify RPM/APK signatures | Currently skipped at payload install; SHA-256 pin only (Ember audit P-03) | Missing — package manager path would provide it |
| Source and licence collection | Collect SRPM/APK sources and licence files | `docs/release-engineering.md` §12; Ember audit RELEASE-5/14 | Yes — stays |
| Build sandbox/Ginux | Isolate build steps | Existing builder/Ginux machinery | Needed for a build-only package-manager path |
| Installed system without dnf/apk | Independence and no package manager on the shipped OS | `README.md` §1; `docs/product-handoff.md` §2.10 | Yes — stays |

### Why it holds up, or doesn't
- **Best case:** Every effect is explicit in Rhai, the build needs no package manager, no RPM database or dnf state is created, and effects are auditable in one place. This was the intention of the owner's “dnf/apk never run here” rule.
- **Confirmed:** The hand-replay machinery is real and large (`rpm-effects.rhai` 516 lines; `alpine-apk-package-effects.rhai` 375 lines); the audits found real missing-effect bugs (PAM/SSH/audit baseline, CA trust, hwdb, locale archive, sysusers duplicate IDs, presets, package signatures skipped); `docs/product-handoff.md` §2.10 states dnf/apk never run; the installed system currently has no package manager.
- **Inferred:** That running `dnf --installroot` (or `apk --root`) in a build sandbox from the locked mirror would execute the needed scriptlets correctly and offline, and that removing the package manager, DB and caches from the shipped root would preserve independence. A prototype is needed to measure the diff and catch scriptlet side effects.

### Alternatives
| Option | Cost | Gives up |
|---|---|---|
| Current hand-replay of package effects in Rhai | 891 lines of effect code; recurring missed-effect bugs; package signatures skipped | Correct package installation for free |
| Run dnf/apk only in a build sandbox on the locked local mirror, then remove package manager/DB/caches | Build tooling and scriptlet execution must be isolated/deterministic; owner must revise “dnf/apk never run here” to “never on the installed system” | The “no package manager in build” purity rule; gains correct scriptlets and signature verification |
| Use an upstream distro rootfs directly | Much simpler build | Independence, own installer/Recipe/recab/update; not the product |
| Build every package from source | Correct control, huge cost | Fedora/Alpine parts supplier route |

Pick: **run the package manager only in the build sandbox, then strip it from the shipped root**, because it meets the same installed-system need with far less hand-replayed machinery and fewer missed-effect and signature bugs. This is the owner's rule to change, not a defect in one function.

### What disappears, and what stays
- **Stays:** base/desktop/apps locks and mirror, own kernel, installer, Recipe, recab, update/release engineering, source and licence collection, and the shipped system with no dnf/apk.
- **Disappears or shrinks:** most of `rpm-effects.rhai` and `alpine-apk-package-effects.rhai` (PAM, SSH, audit, CA trust, crypto policies, hwdb, locale archive, sysusers, runtime links, presets) and the recurring class of “package script effect was missed” bugs; package signature verification comes from the package manager path.
- **Unneeded under this idea:** hand-replaying package manager scriptlets in Rhai.

### Next step
- **Do first:** prototype, in a throwaway build sandbox, installing the Levitate base lock with `dnf --installroot` from the local mirror, running scriptlets offline, then removing dnf/rpmdb/caches; diff the resulting rootfs against the current builder and list which `rpm-effects.rhai` functions disappear.
- **Right either way:** verify package signatures in the build/lock path and keep the explicit effect list as a test oracle for any effect still written in Rhai.
- **This audit is wrong if:** package-manager scriptlets cannot run deterministically/offline in the sandbox, cannot be cleanly stripped, or the diff shows no meaningful simplification; then the hand replay is the better tradeoff.

### Harm happening now
No incident observed. The Levitate builder shares the hand-replay design; the Ember audit found missing package effects and skipped package signatures, and those gaps are patched by hand rather than removed by construction.

### What changed since the last audit
None — first root-idea audit. The 2026-12-21 Ember audit supplied concrete evidence of the hand-replay failure class (missing PAM/SSH/audit effects, CA trust, hwdb, locale, sysusers, signatures), which strengthens the case for revisiting the build-time rule.

## Skipped candidates

- **Recipe as the only software path / everything above the minimal base installed through Recipe:** this is the owner's given product premise (`README.md` §2; `docs/product-handoff.md` §1a, §2.4). It is a coherent root choice and was not judged as a bad idea; its defects (unsigned index, port-only Ginux egress, package signatures) are parts-level findings in the Ember audit/backlog, not a reason to overturn Recipe.
- **Ginux as the build sandbox:** upstream project (`tools/ginux`), used by Recipe; its confinement limits are real and documented, but it is not the root of LevitateOS and is not judged here.
- **Own login screen (`reclogin`), desktop prebuilts, custom XLibre on AcornOS:** smaller feature-level choices; not judged in this root pass. They can be judged in their own sections later.
- **Already-reversed roots:** `levitate-agent` and GUI agent integration (removed by `docs/product-handoff.md` §3); recab's sealed-candidate lifecycle (rejected in §2.2/§5.7); baked-in desktop (superseded by §2.4); and the recmcp chat-question-as-consent model (superseded by `docs/ai-accounts.md`, though still present in code) are not presented as new findings — only what remains of them is noted above.
