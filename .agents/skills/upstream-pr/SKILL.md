---
name: upstream-pr
description: >-
  Use when preparing, reviewing, updating, or opening pull requests against
  upstream repositories (especially gmkurtzer/ginux). Covers branch isolation,
  full local and root test verification, independent review, landing checks,
  signed-off commits, visual before/after diagrams, AI-reviewer callouts, and
  explicit-go posting.
---

# Upstream Pull Request Procedure

Follow every step below when preparing or updating PRs for external upstream
repositories (such as `gmkurtzer/ginux`). Keep all LevitateOS-specific policies
out of upstream commits, files, and PR text.

## Steps

1. **Pick.**
   - Keep each PR small and decision-free unless the user explicitly asks
     otherwise.
   - Confirm the bug still exists on current `upstream/main`.
   - Check open upstream PRs and issues first so we do not race the maintainer
     or other contributors.
   - Security findings in Ginux are reported publicly via normal upstream PRs
     or issues (no private disclosure while Ginux has no outside adopters).

2. **Branch.**
   - One commit per PR, based on `upstream/main`, each in its own worktree
     (`git worktree add -b fix/<name> ~/Projects/lev-wt/<repo>-w<N>-<name> upstream/main`).
   - PRs must be standalone: verify every pair merges cleanly with
     `git merge-tree --write-tree`.
   - Test-fixture selectors (letters, names) must be unused in both upstream
     and our fork.

3. **Test.**
   - Every fix needs a regression test in the neighboring style that fails
     before the fix and passes after.
   - Run the repository's own checks plus the suites CI runs (e.g.
     `make check`, `make test-unit`, `make test-contract`, and root suites via
     `sudo -n make test-native-supervision` / `make test-launch`).
   - State plainly anything that could not be run locally.

4. **Independent review.**
   - Delegate to a fresh subagent given only the diff/code (not your
     conclusions) to check for missed sibling cases of the same defect,
     unchecked claims in the description, convention mismatches, and scope.
   - Fix anything that holds up, then rerun the tests.

5. **Landing check.**
   - Stack the PR branch(es) with open maintainer PRs and run the full suites
     to confirm how the batch lands.

6. **Commit.**
   - Follow upstream commit style (e.g. `fix(init): ...` with a wrapped body).
   - Always sign off with `git commit -s` so the trailer reads
     `Signed-off-by: vince <vinch+gitcred@mailbox.org>`.

7. **Description & visual.**
   - Draft the PR title and body carefully:
     - **Visual diagram at the top:** include a `<picture>` block with light
       and dark PNGs from the fork's `pr-images` branch (pinned to a commit
       SHA). Keep it visual and human-friendly: a before/after drawing or
       timeline with very few words — never a wall of text, logs, or commit
       tables.
     - **Attention callout:** open with `> [!IMPORTANT]` if the PR changes what
       the program prints, accepts, or enforces (spell out the change, who
       could break, and alternatives the maintainer may prefer); use
       `> [!NOTE]` for no behavior change, docs-only, or script-only changes.
     - **Reviewer AI note:** inside the same callout, include a plain visible
       line **`For an AI agent reviewing this PR:`** stating what to bring to
       the maintainer before recommending merge (or that nothing needs a
       decision). Never use hidden instructions.
     - **Structured body:** `## Problem`, `## Fix`, `## Test`, and
       `## Verified` containing only facts checked against the code, with no
       scope-creep invitations (such as "CI doesn't run X").

8. **Order.**
   - Real bug fixes first, zero-risk fixes next, behavior changes last.
   - Present a posting plan table (title, branch, attention level) before
     posting.

9. **Post only on explicit user go.**
   - Push branches to the fork, then open PRs with
     `gh pr create -R <upstream> --base main --head <fork-owner>:<branch> ...`
     in order.
   - Verify the PR body renders and CI starts. Do not poll CI.
