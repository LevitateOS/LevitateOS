# EmberOS 1.2 serial 3 audit evidence archive

Date: 2026-12-21. Target: published EmberOS 1.2 serial 3 (source `c0f734b9`).

This directory preserves the raw agent evidence behind the consolidated
documents in `docs/`:

- `raw/` — the 20 Muse Ember 1.1 adversarial audit reports (`01`–`20`) and
  `CONTEXT.md`, plus `all-findings.json` with the 221 raw finding records.
- `deepseek-reviews/` — the 20 concurrent DeepSeek V4.1 Flash 1214 adversarial
  review reports and `CONTEXT.md`.

Consolidated documents:

- `../production-readiness-audit-emberos-2026-12-21.md` — the 20-agent audit
  and all 221 raw findings.
- `../production-readiness-audit-emberos-2026-12-21-review.md` — the DeepSeek
  adversarial review and aggregate verdicts.
- `../production-readiness-audit-emberos-2026-12-21-adjudication.md` — the
  4M-context Grand Adjudication plus lens reconciliation.
- `../production-readiness-audit-emberos-2026-12-21-backlog.md` — the
  canonical, deduplicated work queue.
- `../production-readiness-audit-emberos-2026-12-21-lens-{attack-graph,release-truth,meta-review}.md`
  — the three concurrent full-context lens reports.

These are read-only evidence records; product code was not changed by the
audit, review, adjudication or lens passes.
