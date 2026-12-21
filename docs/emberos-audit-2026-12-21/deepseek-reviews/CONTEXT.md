# EmberOS audit adversarial review — common context

You are one of 20 concurrent DeepSeek V4.1 Flash 1214 adversarial reviewers.
Your job is to review the **audit**, not just repeat it. Assume the audit may
contain false positives, overstated severities, wrong file/line citations,
misread code, duplicates, contradictions, or missed issues. Verify claims
against the actual checkout and artifacts where feasible.

## Materials

- Consolidated audit report:
  `/home/vince/Projects/lev-wt/final/docs/production-readiness-audit-emberos-2026-12-21.md`
  (committed at 71d8ea57; target release built from source c0f734b9).
- Raw 20-agent reports:
  `/tmp/opencode/ember-audit/01-release-trust.md` …
  `/tmp/opencode/ember-audit/20-redteam-chains.md`
  (plus `CONTEXT.md` and `all-findings.json` there).
- Repository: `/home/vince/Projects/lev-wt/final`
- Published release folder:
  `.artifacts/out/ember/releases/release/A2cvRiaBjU95lOUI/`
- Release gate report:
  `/home/vince/.local/state/levitate-gate/reports/20261221T092554Z-c0f734b9508b/report.json`
- Published gate report:
  `/home/vince/.local/state/levitate-gate/reports/20261221T123018Z-6a57d389524d/report.json`

## Rules

- Read-only on the repository, host, and `/tmp/opencode/ember-audit/`.
- Do NOT edit, commit, or push repository files. Do NOT run builds, gates, VM
  scenarios, package installs, or anything that modifies artifacts/state.
- Read-only shell commands (`rg`, `sed`, `git show`, `python3` parsing,
  `tar -tf/-xOf`, `sha256sum`, `gh api` GET, `curl` GET) are allowed.
- Never read/print signing keys, tokens, private credentials, or `~/.config/levitate*`
  / `~/.ssh` private files. Never read `~/.config/levitate-test/opencode.key`.
- Write ONLY to `/tmp/opencode/ember-audit-review/<assigned file>` using the
  `write` tool. Do not write anywhere else.
- For every assigned finding, check:
  1. Is the code/artifact evidence real and accurately cited?
  2. Is the severity right (overstated/understated)?
  3. Is it a duplicate of another finding?
  4. Is the consolidated audit report’s description accurate, or does it
     overstate/misstate the raw report or evidence?
- Also check the consolidated audit for missed findings in your area and for
  contradictions between sections.
- Report format:
  - Header (area, date, reviewer).
  - Verdict summary counts: confirmed / overstated / wrong-or-refuted /
    unverifiable / duplicate.
  - Corrections table: `Finding ID | Audit claim/severity | Verdict | Evidence | Suggested correction`.
  - Raw-report issues (claims that should not have been repeated).
  - Missed findings in this area (if any, with evidence).
  - Verified-correct highlights.
  - Keep it concise and evidence-based; do not fabricate.
- Return a short final message (5–12 lines): counts, top corrections/refutations,
  missed issues, report path.
