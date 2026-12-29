//! The gate of every image build: nothing starts while something of our own is not current, a
//! locked RPM or apk package is not the newest, or a recipe of the system pins an older program
//! than its maker's newest. It collects all the problems and refuses once, listing each with what
//! to do about it. An open request, a newer package and a newer program can be waived
//! (`--without`, on the owner's word). At a HEAD exactly at a tag the "is it the tip" and newest
//! comparisons are skipped, so a published release can be rebuilt.
//!
//! On the development computer `renew` makes things current first; this is what it starts from
//! ([`person_problems`]) and the last guard behind it, also on the build machine.
//!
//! What is newest is asked at the start of every new image build. A push or a new package never
//! stops one already under way: a pass is recorded per superproject commit, in the git directory
//! all worktrees share. A build takes the record for [`BUILD_AGE_SECS`] and only until an image
//! was built with it, which is a build tried again; the gate takes it for [`GATE_AGE_SECS`]. The
//! record names the distros that were checked: another distro's are still asked, and a distro
//! with a waived package is not named. Everything else is checked every time.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds a `git ls-remote` may take before the remote counts as unreadable.
const REMOTE_TIMEOUT_SECS: &str = "20";

/// How long a recorded pass stands in for the comparisons, in a gate run and in a build that is
/// tried again.
const GATE_AGE_SECS: u64 = 3 * 24 * 60 * 60;
const BUILD_AGE_SECS: u64 = 12 * 60 * 60;

/// The gate sets this for the builds it starts: they belong to its run and take its record, and
/// they build where the gate runs.
pub const GATE_BUILD_ENV: &str = "LEVITATE_GATE_BUILD";

pub fn in_gate() -> bool {
    std::env::var_os(GATE_BUILD_ENV).is_some()
}

/// One pass of [`require_current`] that compared the remotes.
#[derive(Serialize, Deserialize)]
struct Pass {
    commit: String,
    checked_at: u64,
    /// The distros whose packages were current.
    #[serde(default)]
    packages: Vec<String>,
    /// An image was built with it, so the next build is a new one and asks again.
    #[serde(default)]
    built: bool,
}

/// What a person has to put right before anything is renewed or built: open requests, uncommitted
/// work, and a repository that is not at the tip of its remote (not for a build tried again, which
/// a push since does not stop).
pub fn person_problems(root: &Path, distros: &[String], without: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    for distro in distros {
        problems.extend(crate::tasks::latest::build_blockers(root, distro, without).into_iter().map(|p| format!("[{}] {}", p.id, p.text)));
    }
    let compare = !tagged(root) && !retry(root, distros).is_ok_and(|kept| kept.is_some());
    std::thread::scope(|scope| {
        let mut repos = vec![scope.spawn(move || repo_problems(root, "the superproject", None, compare))];
        match submodules(root) {
            Ok(subs) => repos.extend(
                subs.into_iter().map(|(path, pin)| scope.spawn(move || repo_problems(&root.join(&path), &path, Some(&pin), compare))),
            ),
            Err(e) => problems.push(format!("cannot list the submodules: {e:#}")),
        }
        for repo in repos {
            problems.extend(repo.join().unwrap_or_else(|_| vec!["a repository check panicked".into()]));
        }
    });
    problems
}

/// HEAD is a published release, which is built again as it was.
pub fn tagged(root: &Path) -> bool {
    git(root, &["describe", "--exact-match", "--tags", "HEAD"]).is_ok()
}

/// The record of an earlier try to build this commit, which may keep the packages it had.
pub fn retry(root: &Path, distros: &[String]) -> Result<Option<(String, String)>> {
    let head = git(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let pass = recorded(&pass_dir(root)?, &head, false).filter(|pass| distros.iter().all(|d| pass.packages.contains(d)));
    pass.map(|pass| Ok((format!("{head}.json"), serde_json::to_string(&pass)?))).transpose()
}

/// Record that HEAD is the newest, with the newest packages for `distros`: the name of the file
/// and its text, which the build machine gets too.
pub fn record_pass(root: &Path, distros: &[String]) -> Result<(String, String)> {
    let head = git(root, &["rev-parse", "HEAD"])?.trim().to_string();
    let pass = Pass { commit: head.clone(), checked_at: now(), packages: distros.to_vec(), built: false };
    record(&pass_dir(root)?, &pass)?;
    Ok((format!("{head}.json"), serde_json::to_string(&pass)?))
}

/// The image was built: the next build of this commit asks again. Not for the gate's own builds.
pub fn image_built(root: &Path) -> Result<()> {
    if in_gate() {
        return Ok(());
    }
    let dir = pass_dir(root)?;
    if let Some(mut pass) = recorded(&dir, git(root, &["rev-parse", "HEAD"])?.trim(), true) {
        pass.built = true;
        record(&dir, &pass)?;
    }
    Ok(())
}

/// Refuse, listing every problem, unless the recipes pin the current prebuilts, the superproject
/// and every submodule are committed, and each is at the tip of its remote's default branch,
/// docs/requested.toml has no open request for a distro to build and its package locks are
/// current. With a recorded pass of HEAD the remotes are not compared again, nor the packages
/// and recipes of the distros it names. `gate`: the check is of a gate run, not of a new build.
pub fn require_current(root: &Path, distros: &[String], without: &[(String, String)], gate: bool) -> Result<()> {
    let tagged = tagged(root);
    let head = git(root, &["rev-parse", "HEAD"])?.trim().to_string();
    // A HEAD at a tag neither reads nor writes records: its remotes were never compared.
    let records = if tagged { None } else { Some(pass_dir(root)?) };
    let passed = records.as_deref().and_then(|dir| recorded(dir, &head, gate));
    let compare = !tagged && passed.is_none();
    let mut problems = Vec::new();
    // The distros whose packages were asked now and found current without a waiver.
    let mut current = Vec::new();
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
        let mut repos = vec![scope.spawn(|| repo_problems(root, "the superproject", None, compare))];
        match submodules(root) {
            Ok(subs) => {
                for (path, pin) in subs {
                    repos.push(scope.spawn(move || repo_problems(&root.join(&path), &path, Some(&pin), compare)));
                }
            }
            Err(e) => problems.push(format!("cannot list the submodules: {e:#}")),
        }
        let packages: Vec<_> = distros
            .iter()
            .filter(|distro| !tagged && !passed.as_ref().is_some_and(|pass| pass.packages.contains(distro)))
            .map(|distro| (distro, scope.spawn(move || crate::tasks::latest::package_blockers(root, distro, without))))
            .collect();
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
        for (distro, check) in packages {
            match check.join() {
                Ok((found, waived)) => {
                    // A later run without the waiver must not inherit it.
                    if !waived && found.is_empty() {
                        current.push(distro.clone());
                    }
                    problems.extend(found.into_iter().map(|p| format!("[{}] {}", p.id, p.text)));
                }
                Err(_) => problems.push("a package lock check panicked".into()),
            }
        }
    });
    if problems.is_empty() {
        if let Some(pass) = &passed {
            eprintln!(
                "[info] commit {} was the newest at {}; what was pushed since goes into the next release",
                &head[..12],
                crate::tasks::gate::utc(pass.checked_at)
            );
        }
        // A held record is written again only to name more distros; its age stays.
        if let Some(dir) = records
            && (passed.is_none() || !current.is_empty())
            && git(root, &["rev-parse", "HEAD"])?.trim() == head
        {
            let mut pass = passed.unwrap_or_else(|| Pass { commit: head.clone(), checked_at: now(), packages: Vec::new(), built: false });
            pass.packages.append(&mut current);
            if let Err(e) = record(&dir, &pass) {
                eprintln!("[warn] this pass is not recorded, so the next step compares again: {e:#}");
            }
        }
        return Ok(());
    }
    let list: Vec<String> = problems.iter().map(|p| format!("  - {p}")).collect();
    Err(crate::util::exit::missing(
        format!(
            "no image build starts while something of ours or a package is not current; {} problem(s):\n{}",
            problems.len(),
            list.join("\n")
        ),
        "fix every item above (commit and push, update the submodules, finish the request). Newer packages, programs and \
         prebuilts of ours are moved by `cargo xtask build PRODUCT DISTRO` itself on the development computer; run it there",
    ))
}

/// The records' folder, in the git directory every worktree of this repository shares.
fn pass_dir(root: &Path) -> Result<PathBuf> {
    Ok(root.join(git(root, &["rev-parse", "--git-common-dir"])?.trim()).join("levitate-newest"))
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The record of a pass of `head` that still holds, for a gate run or for a build tried again.
fn recorded(dir: &Path, head: &str, gate: bool) -> Option<Pass> {
    let pass: Pass = serde_json::from_slice(&fs::read(dir.join(format!("{head}.json"))).ok()?).ok()?;
    let age = if gate { GATE_AGE_SECS } else { BUILD_AGE_SECS };
    (pass.commit == head && (gate || !pass.built) && now().saturating_sub(pass.checked_at) <= age).then_some(pass)
}

fn record(dir: &Path, pass: &Pass) -> Result<()> {
    let head = &pass.commit;
    fs::create_dir_all(dir)?;
    // Written beside and renamed, so another worktree never reads half a record.
    let partial = dir.join(format!(".{head}.{}", std::process::id()));
    fs::write(&partial, serde_json::to_vec_pretty(pass)?)?;
    fs::rename(&partial, dir.join(format!("{head}.json")))?;
    Ok(())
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
fn repo_problems(dir: &Path, name: &str, pin: Option<&str>, compare: bool) -> Vec<String> {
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
    if !compare {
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

pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    run(Command::new("git").args(args).current_dir(dir), &format!("git {}", args.join(" ")))
}

fn run(cmd: &mut Command, what: &str) -> Result<String> {
    let out = cmd.output().map_err(|e| anyhow::anyhow!("{what}: {e}"))?;
    if !out.status.success() {
        anyhow::bail!("{what} failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}
