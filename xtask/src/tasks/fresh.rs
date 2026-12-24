//! The gate of every image build: nothing starts while something of our own is not current.
//! Third-party versions are no part of it. It collects all the problems and refuses once,
//! listing each with what to do about it. Only an open request can be waived (`--without`, on
//! the owner's word). At a HEAD exactly at a tag the "is it the tip" comparisons are skipped,
//! so a published release can be rebuilt.

use anyhow::Result;
use std::path::Path;
use std::process::Command;

/// Seconds a `git ls-remote` may take before the remote counts as unreadable.
const REMOTE_TIMEOUT_SECS: &str = "20";

/// Refuse, listing every problem, unless the recipes pin the current prebuilts, the superproject
/// and every submodule are committed, and each is at the tip of its remote's default branch,
/// and docs/requested.toml has no open request for a distro to build.
pub fn require_current(root: &Path, distros: &[String], without: &[(String, String)]) -> Result<()> {
    let tagged = git(root, &["describe", "--exact-match", "--tags", "HEAD"]).is_ok();
    let mut problems = Vec::new();
    for distro in distros {
        for p in crate::tasks::latest::build_blockers(root, distro, without) {
            problems.push(format!("[{}] {}", p.id, p.text));
        }
    }
    std::thread::scope(|scope| {
        let pins: Vec<_> = crate::tasks::check::PREBUILT_PINS
            .iter()
            .map(|&(_, recipe, family, assets)| {
                scope.spawn(move || crate::tasks::check::prebuilt_pins(root, recipe, family, assets))
            })
            .collect();
        let mut repos = vec![scope.spawn(|| repo_problems(root, "the superproject", None, tagged))];
        match submodules(root) {
            Ok(subs) => {
                for (path, pin) in subs {
                    repos.push(scope.spawn(move || repo_problems(&root.join(&path), &path, Some(&pin), tagged)));
                }
            }
            Err(e) => problems.push(format!("cannot list the submodules: {e:#}")),
        }
        for pin in pins {
            match pin.join() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => problems.push(format!("{e:#}")),
                Err(_) => problems.push("the prebuilt pin check panicked".into()),
            }
        }
        for repo in repos {
            problems.extend(repo.join().unwrap_or_else(|_| vec!["a repository check panicked".into()]));
        }
    });
    if problems.is_empty() {
        return Ok(());
    }
    let list: Vec<String> = problems.iter().map(|p| format!("  - {p}")).collect();
    Err(crate::util::exit::missing(
        format!("no image build starts while something of ours is not current; {} problem(s):\n{}", problems.len(), list.join("\n")),
        "fix every item above (commit and push, update the submodules, move our prebuilt pins, finish the request), then run the build again",
    ))
}

/// Every submodule path of HEAD with the commit HEAD pins.
fn submodules(root: &Path) -> Result<Vec<(String, String)>> {
    let tree = git(root, &["ls-tree", "-r", "HEAD"])?;
    Ok(tree
        .lines()
        .filter_map(|line| {
            let (meta, path) = line.split_once('\t')?;
            let mut fields = meta.split_whitespace();
            (fields.next()? == "160000").then(|| (path.to_string(), fields.nth(1).unwrap_or_default().to_string()))
        })
        .collect())
}

/// What is out of date in one repository: `pin` is the commit the superproject pins for a
/// submodule (`None` for the superproject itself).
fn repo_problems(dir: &Path, name: &str, pin: Option<&str>, tagged: bool) -> Vec<String> {
    let mut found = Vec::new();
    if !dir.join(".git").exists() {
        return vec![format!("{name} is not checked out; run `git submodule update --init {name}`")];
    }
    match git(dir, &["status", "--porcelain", "--ignore-submodules=all"]) {
        Ok(status) if !status.trim().is_empty() => {
            found.push(format!("{name} has uncommitted changes ({} paths); commit and push them", status.lines().count()))
        }
        Ok(_) => {}
        Err(e) => found.push(format!("cannot read the state of {name}: {e:#}")),
    }
    let head = match git(dir, &["rev-parse", "HEAD"]) {
        Ok(head) => head.trim().to_string(),
        Err(e) => {
            found.push(format!("cannot read HEAD of {name}: {e:#}"));
            return found;
        }
    };
    if let Some(pin) = pin.filter(|pin| *pin != head) {
        found.push(format!(
            "{name} is checked out at {} but the superproject pins {}; run `git submodule update {name}`, or commit the pointer if the checkout is the newer one",
            &head[..12],
            &pin[..12]
        ));
    }
    if tagged {
        return found;
    }
    // The tip of the remote's default branch (the superproject's is master).
    let branch = if pin.is_none() { "refs/heads/master" } else { "HEAD" };
    match remote_tip(dir, branch) {
        Ok(tip) => {
            let have = pin.unwrap_or(&head);
            if tip != have {
                let what = if pin.is_none() { "HEAD" } else { "the pin" };
                found.push(format!(
                    "{name}: {what} {} is not the tip of origin's {} ({}); {}",
                    &have[..12],
                    if pin.is_none() { "master" } else { "default branch" },
                    &tip[..12.min(tip.len())],
                    if pin.is_none() { "pull and rebase, or push" } else { "push the submodule, or move the pin to its tip" }
                ));
            }
        }
        Err(e) => found.push(format!("{name}: {e:#}; an unreadable remote is never taken as up to date")),
    }
    found
}

/// The commit `git ls-remote origin <branch>` reports, read with a time limit.
fn remote_tip(dir: &Path, branch: &str) -> Result<String> {
    let out = run(
        Command::new("timeout")
            .args([REMOTE_TIMEOUT_SECS, "git", "ls-remote", "origin", branch])
            .current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes -o ConnectTimeout=10"),
        "reading origin",
    )?;
    out.split_whitespace()
        .next()
        .map(str::to_string)
        .filter(|tip| tip.len() == 40)
        .ok_or_else(|| anyhow::anyhow!("origin has no {branch}"))
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    run(Command::new("git").args(args).current_dir(dir), &format!("git {}", args.join(" ")))
}

fn run(cmd: &mut Command, what: &str) -> Result<String> {
    let out = cmd.output().map_err(|e| anyhow::anyhow!("{what}: {e}"))?;
    if !out.status.success() {
        anyhow::bail!("{what} failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
