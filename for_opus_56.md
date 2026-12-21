You are doing two things for LevitateOS:
1. Perform an independent root-idea audit of LevitateOS from scratch.
2. Adversarially review the existing root-idea audit at ROOT_IDEA_AUDIT.md (commit 3aae1162) and report where it is right, overstated, wrong, or missing something.

Work read-only on the repository. Do not edit product code or the existing ROOT_IDEA_AUDIT.md or any existing audit/review document. Write only the two new files named below. Never read signing keys, tokens, private credentials, or ~/.config/levitate* / ~/.ssh private files. Do not run builds, gates, VM scenarios, installs, or anything that modifies artifacts. Read-only shell commands (rg, sed, git show, python3, gh api GET, curl GET) are fine.

If the `root-idea-audit` skill is available, load it first and follow its method and template strictly. If it is not available, use the method described below.

Repository: your clean LevitateOS/LevitateOS checkout. The baseline audit is ROOT_IDEA_AUDIT.md at commit 3aae1162 (fetch origin/master if missing). Read it completely before starting, but do not treat its conclusions as answers: treat it as evidence and challenge it.

=====================================================================
PART 1 — INDEPENDENT ROOT-IDEA AUDIT
=====================================================================

Scope: LevitateOS as a whole product (Fedora 45 / Plasma / A/B and mutable installs), including shared tools (Recipe, Ginux, recab, recupdate, recinit, recstrap, recboot, recmcp, reclogin, desktop apps, builder) as they serve LevitateOS. Judge EmberOS and AcornOS only where they share the idea; AcornOCI is out of scope. Do not question whether LevitateOS should exist or whether the owner should build something else — the project purpose is given. Judge the big choices about how it is done.

Method:
- Read decisions before code: README.md, docs/product-handoff.md, docs/ai-accounts.md, docs/desktop.md, docs/desktop-todo.md, docs/release-engineering.md, docs/support-policy.md, docs/production-readiness-designs/README.md and relevant design notes, docs/production-readiness-audit-levitateos-2026-12-13.md, docs/production-readiness-audit-emberos-2026-12-21-adjudication.md and backlog, tools/recab/REQUIREMENTS.md, git log/churn and area sizes. Read code only to confirm or break a link in a chain.
- State the real problem in one sentence that names no part of the current solution.
- Trace the major machines upward: why does each exist — consequence, choice, or real need? Back each step with file/line or mark it inferred. Read the chain back down.
- List candidates of different kinds (wrong problem, serves no purpose here, too early, wrong person/place, built instead of bought, too general, wrong mechanism, guarding/explaining, split/copied), then pick at most three root ideas. Say which strong candidates you skipped and why.
- Judge each root idea as if the repository were blank: best case, confirmed facts, inferred facts, real alternatives with their costs and what they give up, what disappears/stays, smallest first step, what would prove the audit wrong, and harm happening now.
- Look for roots already reversed: levitate-agent/GUI agent integration (docs/product-handoff.md §3), recab's sealed-candidate lifecycle (§2.2/§5.7), baked-in desktop (§2.4), and the recmcp chat-question-as-consent model (superseded by docs/ai-accounts.md). Do not present these as new findings; mention only what remains.
- Use verdicts: Good idea / Good idea once / Bad idea / Can't tell yet. Name the condition for Good idea once; name the simpler route for Bad idea; name the one fact for Can't tell yet.
- Follow the root-idea-audit report template exactly (Scope heading with Verdict, In one sentence, Decision: Open, Audited, Covers, Read; The real problem; The root idea; Trace; Kinds considered; Rejected as the root; Machines table; Why it holds up, or doesn't; Alternatives table; Pick; What disappears, and what stays; Next step; Harm happening now; What changed since the last audit).
- Write your independent report to ROOT_IDEA_AUDIT_INDEPENDENT.md. Do not overwrite ROOT_IDEA_AUDIT.md.

=====================================================================
PART 2 — ADVERSARIAL REVIEW OF THE BASELINE ROOT_IDEA_AUDIT.md
=====================================================================

The baseline (commit 3aae1162) judges three root ideas:
1. Marked AI + root + recab A/B safety net — verdict Good idea. It argues the marked-cgroup/sudo-PAM/recab/sealed-log design in docs/ai-accounts.md is coherent as a tripwire (not a wall), and that the current recmcp grant/helper/chat-question machinery implements the superseded "question is the safety" model and should not be hardened as the final design.
2. Mutable as a first-class parallel install/update mode — verdict Good idea once. It argues mutable was justified when A/B roots were fixed at 20 GiB, but with 12 GiB default / 8 GiB minimum roots and a 32 GB minimum disk the condition is gone; mutable duplicates the update path and gives up recab rollback.
3. Hand-replaying RPM/APK package script effects instead of running the package manager in the build — verdict Bad idea. It argues the builder should run dnf/apk only in a build sandbox on the locked mirror and strip it from the shipped root, instead of maintaining rpm-effects.rhai / alpine-apk-package-effects.rhai.

Review the baseline adversarially. Do not simply agree. For each of the three sections:
- Is the stated root actually the root, or a consequence/defect below it?
- Is the verdict supported by the evidence, or should it be Good idea once / Bad idea / Can't tell yet?
- Are the traced links real and accurately cited? Check every important file:line citation against the checkout and report wrong or stale citations.
- Are the alternatives fairly costed and complete? Name any serious alternative the baseline missed.
- Are owner decisions respected as choices (not needs)? Where the baseline challenges an owner rule (e.g. "dnf/apk never run here or on an installed system", mutable first-class, AI runs as the person), is the evidence strong enough, and is it clearly marked as the owner's call?
- Are the "Machines" and "What disappears/stays" lists accurate? Is anything claimed as unneeded actually needed for another reason?
- Is "Harm happening now" accurate and not overstated?
- Check the skipped candidates: should any have been judged instead (e.g. Recipe as sole package manager, independent OS built from Fedora packages, Ginux as sandbox, own login screen/prebuilts, A/B shared /etc/var, release engineering, multi-OS variants)?

Specifically verify these baseline claims against the repository:
- docs/ai-accounts.md really supersedes recmcp grants/chat questions; what is built vs only designed; whether "Good idea" is justified given the untested root tests and open holes in §10/§11.
- The A/B root sizing claim (docs/website/src/releases/levitateos-1.2.json:18) and whether A/B really fits a 32 GB minimum disk; whether mutable has a non-disk-size reason the baseline missed.
- docs/release-engineering.md:218 ("mutable system has no second root to fall back to"), docs/product-handoff.md §2.2/§5.5/§2.10, and the Ember audit's mutable findings (UPD-1..UPD-6).
- The size and claims about distro/builder/os-recipes/rpm-effects.rhai (516 lines) and alpine-apk-package-effects.rhai (375 lines); whether the Ember audit really found the missing-effect/signature problems cited; whether a build-sandbox dnf/apk path is feasible offline/deterministically and can be stripped cleanly; whether the owner rule forbids it or only forbids it on the shipped system.

Write the adversarial review to ROOT_IDEA_AUDIT_REVIEW.md with:
- A bottom-line verdict on the baseline (sound / partly sound / wrong) and why.
- A corrections table: Baseline finding/verdict | Your verdict (confirmed / overstated / refuted / can't tell) | Evidence (file:line or command) | Suggested correction.
- Factual/citation errors in ROOT_IDEA_AUDIT.md.
- Missed root ideas or missed alternatives.
- What the baseline got right (briefly).
- Recommended next steps / owner decisions, clearly marked as recommendations, not decisions.

Rules for both files:
- Cite evidence with file:line or read-only command output. Mark confidence: confirmed-by-code, confirmed-by-doc, confirmed-by-artifact, inferred, needs-runtime, needs-hardware, owner decision.
- Do not fabricate claims; if an area cannot be verified without a build/root/hardware test, say so.
- Do not modify product code or existing docs. If the repo's rules require committing, commit only ROOT_IDEA_AUDIT_INDEPENDENT.md and ROOT_IDEA_AUDIT_REVIEW.md; never modify ROOT_IDEA_AUDIT.md.
- Return a short final summary (10–20 lines): independent verdicts for up to three root ideas, your review verdict on the baseline, the top corrections/refutations, and the two file paths.
