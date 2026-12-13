//! `pins actions [--update]` and the `workflow pins` step of `cargo xtask check`.
//!
//! Every `uses:` line of every GitHub workflow in the superproject and in each submodule
//! (but `tools/ginux`, upstream's own CI, which we do not rewrite) names a commit: a local
//! path (`./…`), or `owner/repo[/path]@<40 hex>` followed by a `# <tag>` comment that says
//! which tag or branch the commit is. A reusable workflow of the superproject
//! (`LevitateOS/LevitateOS/.github/workflows/<file>@<40 hex>`) names a superproject commit
//! and needs no comment. A line that must stay as it is ends with `# pin-exempt: <reason>`
//! (the reason is required) and is let through. `--update` resolves each tag-pinned line with `gh api` (reads only)
//! and rewrites it; it changes files and nothing else. The owner commits.
//! Design: docs/production-readiness-designs/21-testing-and-ci.md, part 1a.

use anyhow::{Context, Result, bail};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Submodules whose workflows are upstream's, left as they are.
const UPSTREAM: &[&str] = &["tools/ginux"];
/// Reusable workflows of the superproject, pinned by superproject commit.
const SHARED_PREFIX: &str = "LevitateOS/LevitateOS/.github/workflows/";

/// One `uses:` line.
struct Uses {
    file: PathBuf,
    /// 1-based.
    line: usize,
    /// What follows `uses:`, without quotes.
    target: String,
    comment: Option<String>,
}

pub const USAGE: &str = "usage: cargo xtask pins actions [--update]

Lists every `uses:` line of the workflows (superproject and submodules, not tools/ginux)
that is not pinned to a commit. --update resolves each one's tag or branch with
`gh api repos/OWNER/REPO/commits/REF` and rewrites it as `OWNER/REPO[/PATH]@<sha> # REF`.
It only writes files; commit them yourself. A line that must stay unpinned ends with
`# pin-exempt: <reason>`; the reason is required, and such a line is left alone.";

pub fn run(args: &[String]) -> Result<()> {
    let update = match args {
        [what] if what == "actions" => false,
        [what, flag] if what == "actions" && flag == "--update" => true,
        _ => bail!("{USAGE}"),
    };
    let root = crate::util::repo::repo_root()?;
    let all = workflow_uses(&root)?;
    let bad: Vec<&Uses> = all.iter().filter(|u| problem(u).is_some()).collect();
    if bad.is_empty() {
        println!(
            "every uses: line of {} workflow file(s) names a commit",
            files_of(&all)
        );
        for note in shared_notes(&root, &all) {
            println!("note: {note}");
        }
        return Ok(());
    }
    if !update {
        for u in &bad {
            println!("{}", line_message(&root, u));
        }
        bail!(
            "{} uses: line(s) are not pinned to a commit; run cargo xtask pins actions --update, or end a line that must stay as it is with `# pin-exempt: <reason>`",
            bad.len()
        );
    }
    let mut resolved: BTreeMap<String, String> = BTreeMap::new();
    let mut by_file: BTreeMap<PathBuf, Vec<&Uses>> = BTreeMap::new();
    for u in &bad {
        by_file.entry(u.file.clone()).or_default().push(u);
    }
    let mut unresolved = Vec::new();
    for (file, lines) in by_file {
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let mut out: Vec<String> = text.split('\n').map(str::to_owned).collect();
        for u in lines {
            let Some((name, reference)) = u.target.split_once('@') else {
                unresolved.push(format!(
                    "{}: `{}` has no @REF to resolve",
                    where_(&root, u),
                    u.target
                ));
                continue;
            };
            let reference = if is_sha(reference) {
                // A commit without its tag comment: nothing to resolve from.
                unresolved.push(format!(
                    "{}: `{}` has a commit but no `# <tag>` comment; add the tag it is by hand",
                    where_(&root, u),
                    u.target
                ));
                continue;
            } else {
                reference.to_owned()
            };
            let repo: String = name.split('/').take(2).collect::<Vec<_>>().join("/");
            let key = format!("{repo}@{reference}");
            let sha = match resolved.get(&key) {
                Some(sha) => sha.clone(),
                None => {
                    let sha = resolve(&repo, &reference)?;
                    resolved.insert(key, sha.clone());
                    sha
                }
            };
            let original = &out[u.line - 1];
            let indent_end = original.find("uses:").context("the uses: line moved")?;
            let prefix = &original[..indent_end];
            out[u.line - 1] = format!("{prefix}uses: {name}@{sha} # {reference}");
            println!("{}: {name}@{reference} -> {sha}", where_(&root, u));
        }
        std::fs::write(&file, out.join("\n"))
            .with_context(|| format!("writing {}", file.display()))?;
    }
    if !unresolved.is_empty() {
        bail!("{}", unresolved.join("\n"));
    }
    println!(
        "rewritten; check the diff and commit it (a submodule's files in the submodule first)"
    );
    Ok(())
}

/// The `workflow pins` step of `cargo xtask check`: fails on a line that names no commit;
/// returns the notes about stale pins of the shared workflows.
pub fn check(root: &Path) -> Result<Vec<String>> {
    let all = workflow_uses(root)?;
    let bad: Vec<String> = all
        .iter()
        .filter(|u| problem(u).is_some())
        .map(|u| line_message(root, u))
        .collect();
    if !bad.is_empty() {
        bail!(
            "{}\nfix: cargo xtask pins actions --update, or end a line that must stay as it is with \
             `# {EXEMPT} <reason>`",
            bad.join("\n")
        );
    }
    Ok(shared_notes(root, &all))
}

fn files_of(all: &[Uses]) -> usize {
    let mut files: Vec<&PathBuf> = all.iter().map(|u| &u.file).collect();
    files.dedup();
    files.len()
}

fn where_(root: &Path, u: &Uses) -> String {
    format!(
        "{}:{}",
        u.file.strip_prefix(root).unwrap_or(&u.file).display(),
        u.line
    )
}

fn line_message(root: &Path, u: &Uses) -> String {
    format!(
        "{}: `uses: {}` {}",
        where_(root, u),
        u.target,
        problem(u).unwrap_or_default()
    )
}

fn is_sha(text: &str) -> bool {
    text.len() == 40
        && text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// The override: a trailing `# pin-exempt: <reason>` comment.
const EXEMPT: &str = "pin-exempt:";

/// Why a line breaks the rule, or `None`.
fn problem(u: &Uses) -> Option<String> {
    if let Some(reason) = u.comment.as_deref().and_then(|c| c.strip_prefix(EXEMPT)) {
        return reason
            .trim()
            .is_empty()
            .then(|| format!("has `# {EXEMPT}` without a reason; write why it stays unpinned"));
    }
    let target = u.target.as_str();
    if target.starts_with("./") {
        return None;
    }
    if target.starts_with("docker://") {
        return (!target.contains("@sha256:"))
            .then(|| "is a container image; pin it as docker://IMAGE@sha256:<digest>".into());
    }
    let Some((name, reference)) = target.split_once('@') else {
        return Some("names no @REF".into());
    };
    if name.split('/').filter(|part| !part.is_empty()).count() < 2 {
        return Some("is not OWNER/REPO[/PATH]@REF".into());
    }
    if !is_sha(reference) {
        return Some(format!(
            "is pinned by the tag or branch `{reference}`, not by a commit"
        ));
    }
    if u.comment.is_none() && !name.starts_with(SHARED_PREFIX) {
        return Some("names a commit but no `# <tag>` comment saying which release it is".into());
    }
    None
}

/// The workflow files: the superproject's and each submodule's (but [`UPSTREAM`]),
/// plus the templates kept for the releases and sources repositories under
/// `docs/` (they ship as those repositories' workflows, so the pin rule
/// applies to them here, where they can be checked).
fn workflow_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut dirs = vec![
        root.join(".github/workflows"),
        root.join("docs/releases-repo/.github/workflows"),
        root.join("docs/sources-repo/.github/workflows"),
    ];
    let modules =
        std::fs::read_to_string(root.join(".gitmodules")).context("reading .gitmodules")?;
    for line in modules.lines() {
        let Some(rest) = line.trim().strip_prefix("path") else {
            continue;
        };
        let Some(path) = rest.trim_start().strip_prefix('=').map(str::trim) else {
            continue;
        };
        if !UPSTREAM.contains(&path) {
            dirs.push(root.join(path).join(".github/workflows"));
        }
    }
    let mut files = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries {
            let path = entry?.path();
            if matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("yml" | "yaml")
            ) {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn workflow_uses(root: &Path) -> Result<Vec<Uses>> {
    let mut all = Vec::new();
    for file in workflow_files(root)? {
        let text = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start().trim_start_matches("- ").trim_start();
            let Some(rest) = trimmed.strip_prefix("uses:") else {
                continue;
            };
            let (value, comment) = match rest.split_once('#') {
                Some((value, comment)) => (
                    value,
                    Some(comment.trim().to_owned()).filter(|c| !c.is_empty()),
                ),
                None => (rest, None),
            };
            let target = value
                .trim()
                .trim_matches(|c| c == '"' || c == '\'')
                .to_owned();
            if target.is_empty() {
                continue;
            }
            all.push(Uses {
                file: file.clone(),
                line: index + 1,
                target,
                comment,
            });
        }
    }
    Ok(all)
}

/// `gh api repos/OWNER/REPO/commits/REF`: the commit a tag or branch names now.
fn resolve(repo: &str, reference: &str) -> Result<String> {
    let output = Command::new("gh")
        .args([
            "api",
            &format!("repos/{repo}/commits/{reference}"),
            "--jq",
            ".sha",
        ])
        .output()
        .context("running gh (install the GitHub CLI and log in with gh auth login)")?;
    let sha = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() || !is_sha(&sha) {
        bail!(
            "gh api repos/{repo}/commits/{reference} gave no commit: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(sha)
}

/// Notes (not failures) for a submodule that pins a shared workflow of the superproject at a
/// commit older than the file's last change: the change reaches it only when the pin moves.
fn shared_notes(root: &Path, all: &[Uses]) -> Vec<String> {
    let git = |args: &[&str]| -> Option<String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let mut notes = Vec::new();
    for u in all {
        let Some((name, sha)) = u.target.split_once('@') else {
            continue;
        };
        let Some(file) = name.strip_prefix(SHARED_PREFIX) else {
            continue;
        };
        if !is_sha(sha) {
            continue;
        }
        let path = format!(".github/workflows/{file}");
        let Some(last) = git(&["log", "-1", "--format=%H", "--", &path]).filter(|l| !l.is_empty())
        else {
            continue;
        };
        if last == sha {
            continue;
        }
        let current = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["merge-base", "--is-ancestor", &last, sha])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !current {
            notes.push(format!(
                "{} pins {path} at {}, but the file last changed in {}; move the pin to {last} (or later) so the submodule runs the current workflow",
                where_(root, u),
                &sha[..12],
                &last[..12]
            ));
        }
    }
    notes
}
