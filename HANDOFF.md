# Successor handoff

Written 2026-12-22, after the EmberOS 1.2 production release, its adversarial
audits, and the LevitateOS root-idea audit. The repository is on `master` at or
after `a2b743cc`. Other sessions are actively working in the same checkout:
`Cargo.lock` is modified and `tools/recagent` has uncommitted changes. Do not
commit, revert or overwrite those unrelated edits; inspect `git status` first.

## Read first

- `AGENTS.md` — working rules, owner premise, no unit tests, no branches, commit
  and push every completed change, long builds only on explicit permission.
- `docs/product-handoff.md` — settled product rules and the owner's reasons
  (Recipe first, OS exists so Recipe can exist, recab protects an AI with root).
- `docs/ai-accounts.md` — current design for the person's AI and root, the
  2026-12-22 EmberOS root tests (§13) and the remaining work order.
- `docs/requested.toml` — current requested list, including the AI launcher for
  the next LevitateOS and EmberOS.
- `docs/production-readiness-audit-emberos-2026-12-21-adjudication.md` and
  `docs/production-readiness-audit-emberos-2026-12-21-backlog.md` — canonical
  EmberOS findings and deduplicated work queue.
- `ROOT_IDEA_AUDIT.md`, `ROOT_IDEA_AUDIT_INDEPENDENT.md`,
  `ROOT_IDEA_AUDIT_REVIEW.md` — root-idea audit and its correction; the
  baseline audit is partly refuted by the independent review.
- `docs/levitateos-next-release-backlog.md` — earlier LevitateOS backlog; it
  predates the root-idea audit and needs reconciling.

## What was completed

### EmberOS 1.2 serial 3 — published production release

- Published `emberos-3` in `LevitateOS/releases` as production (`prerelease:
  false`) with all 8 assets, signed channel serial 3, tag, sources and mirror
  checks, and the `ssh infra:~/Downloads/emberos-1.2/` copy verified.
- Release gate: 34 cells on `c0f734b9` (33 pass + 1 cached); published-level
  gate: both cold-fetch cells on `6a57d389` passed.
- Website release data and notes deployed to production; live pages show the
  new ISO SHA-512 `a6232057…0dd16`.
- Remaining disclosed limits: no real server hardware records
  (`intel-server`/`amd-server`), no root key/revocation, no SELinux policy
  (`no-mac`), Secure Boot off / UEFI-only, EmberOS 1.0 installer defect, plain
  release key still clear-text.

### EmberOS adversarial audits

- 20 Muse Ember 1.1 agents produced 221 raw findings, archived under
  `docs/emberos-audit-2026-12-21/raw/` with `all-findings.json`.
- 20 concurrent DeepSeek V4.1 Flash 1214 reviewers produced the adversarial
  review and aggregate counts (161 confirmed, 27 overstated, 5 refuted, 28
  primary duplicates, 0 unverifiable); raw reviews are archived under
  `docs/emberos-audit-2026-12-21/deepseek-reviews/`.
- One 4M-context SubQ Savant 1.4 Free Grand Adjudication and three concurrent
  full-context lenses (attack graph, release truth, meta-review) produced the
  canonical backlog. Key result: ten canonical High root causes, no surviving
  Critical; trust root/key custody, unsigned boot chain around preselected LUKS,
  service confinement, per-UID recmcp grant, mutable update resilience, Recipe
  index/egress, backup operability, server storage/NIC drivers, audit
  mutability, and gate/docs overclaims.
- The raw evidence and all consolidated reports are committed; do not
  redo the 20+20 swarm before checking the existing backlog and review.

### LevitateOS root-idea audit and correction

- Baseline `ROOT_IDEA_AUDIT.md` judged three roots: marked AI + recab (Good
  idea), mutable first-class (Good idea once), hand-replayed package effects
  (Bad idea).
- The independent audit/review at `25e10ad4` corrected it:
  - **Split the first root:** recab is Good idea; the marked-cgroup AI design is
    Can't tell yet until root tests/launcher exist. Recab does not undo lasting
    service/firewall changes because `/etc` is shared; `docs/ai-accounts.md` §7
    was corrected and a settings save point was added (`db8f9d8c`).
  - **Mutable is Can't tell yet, not Good idea once:** the disk-size origin was
    not in the record; mutable was an explicit opt-in (“unsafe” with an AI in
    February 2026) and later became first-class without a recorded reason.
    Owner must say who one-root is for; test large updates on 8 GiB A/B roots.
  - **Package effects is Good idea with a missing completeness check**, not Bad
    idea: Recipe installs packages later without scripts too (89 desktop
    packages carry scripts/triggers); many `rpm-effects.rhai` entries are our
    own security policy, not Fedora scripts; signatures are checked at lock
    time; `apk` already runs in the AcornOS build with `--no-scripts`. A lock
    generator script list was added (`0f874b1c`) and gaps closed (`84e1632e`);
    do not move the build to `dnf` on this evidence.
  - **Missed root idea:** shipped stand-alone programs (Firefox first) wait for
    whole signed releases; a signed between-release app update path was
    implemented (`1fcf6ac2`), AcornOS now ships Firefox ESR (`c436ad66`), and
    the AcornOS 1.2 build is held back (`91df75a8`).

## Current state and next steps

1. **AI mark / `tools/recagent`** — active work. EmberOS root tests passed with
   the real check (`docs/ai-accounts.md` §13); the launcher does not exist yet.
   Still to do: LevitateOS root tests (systemd 262), AcornOS (doas/cgroups
   without systemd), launcher and kill switch/ledger, sealed journal on EmberOS
   (systemd 257 lacks gcrypt; open what records marks), polkit, event-agent
   hole 3, desktop apps hole 12. Until the launcher ships, keep small safety
   fixes to the shipped recmcp grant/helper; do not harden the old
   chat-question-as-consent model as if it were the final design.
2. **Mutable install mode** — owner decision: who is one-root for? Before
   choosing A/B only, test a large update on an 8 GiB root and plan how
   existing mutable installs migrate (a second root needs repartitioning).
3. **EmberOS canonical backlog P0** — root key/encryption ceremony and
   revocation floor, signed boot chain/UKI or Secure Boot, retained kernel
   signing key cleanup, recweb loopback/sandboxing, mutable update trial and
   power-loss tests, Recipe index signing/Ginux network, server storage/NIC
   drivers. Check the backlog before starting; many are owner decisions or
   long builds.
4. **EmberOS release/publication truth** — fix the plain-key and
   `boot-files-unencrypted` limits, unqualified “first production release”
   wording, tested-run “desktop” labels, non-draft publish/tag ordering,
   gate→publish file binding, sources-check EmberOS coverage, licence/source
   copy, and the false “every release asset is signed” text.
5. **LevitateOS next release** — reconcile
   `docs/levitateos-next-release-backlog.md` with the Ember canonical backlog
   and root-idea outcomes; remember published LevitateOS 1.2 serial 4 predates
   the shared Dec 21 hardening (PAM/SSH/audit/module signing/kexec/audit=1), so
   a new kernel build and release gate are needed.
6. **Root-idea baseline cleanup** — `ROOT_IDEA_AUDIT.md` still carries its
   original verdicts; the independent files are the correction. Do not act on
   its mutable/package-effects verdicts without reading the review.

## Hard-won process lessons

- **Never read/print signing keys or tokens**, never `--skip-mirror-check`,
  never force-push or delete public releases/tags.
- **Gate:** reconcile origin and submodule tips before starting; do not delete
  install scenario run directories during a gate (later cells such as
  `recmcp-one-root` reuse them); root-owned `.artifacts/sources/index.tsv`
  breaks `release publish` (chown to the publishing user); deploy the website
  from `master`, not a detached submodule HEAD (detached deploys Preview); run
  the published-level gate after every publish; verify the `ssh infra` copy.
- **Release truth:** `release publish` creates a non-draft GitHub release
  before assets/channel; the releases-repo tag pointed at the previous serial;
  gate→publish binds only the ISO SHA-256; check these before the next publish.
- **Root-idea audits:** split independent roots; a “condition gone” must be in
  the record; trace where the work really happens before proposing a simpler
  route; check what is already reversed; don't harden superseded machinery.
- **Subagents:** 20 concurrent works; verify their claims, retry empty
  sessions fresh, and keep raw reports in git for pickup. The 4M-context pilot
  and three lenses worked well for whole-corpus cross-checking.
- **No source edits/pushes while a gate runs**; long builds only when the
  owner explicitly asks; commit/push submodule pointers before superproject
  pointers; leave the tree clean of your own changes.

## Where things are

- Ember audit evidence archive: `docs/emberos-audit-2026-12-21/`
- Ember consolidated reports: `docs/production-readiness-audit-emberos-2026-12-21*.md`
- Root-idea files: `ROOT_IDEA_AUDIT.md`, `ROOT_IDEA_AUDIT_INDEPENDENT.md`,
  `ROOT_IDEA_AUDIT_REVIEW.md`, `for_opus_56.md`
- Levitate backlog: `docs/levitateos-next-release-backlog.md`
- Current AI design/root tests: `docs/ai-accounts.md` (§12–§13)
- Release runbook: `docs/release-runbook.md`; support policy:
  `docs/support-policy.md`; owner product rules: `docs/product-handoff.md`.
