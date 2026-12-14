//! `check licences <distro>`: the licence files of a built system, read from the release run's
//! system tree (`rootfs-source`), with no VM
//! (docs/production-readiness-designs/04-source-and-licence-compliance.md, Verification).
//!
//! - Both: `/usr/share/licenses/levitate-tools/THIRD-PARTY-LICENSES.txt` and
//!   `/usr/share/licenses/ginux/NOTICE` exist.
//! - A tree with the Rust core utilities (every system since they came in): uutils coreutils' `LICENSE` and
//!   `THIRD-PARTY-LICENSES.txt` exist under `/usr/share/licenses/uutils-coreutils/`.
//! - LevitateOS and EmberOS (a tree with sudo-rs): its `COPYRIGHT`, `LICENSE-APACHE`, `LICENSE-MIT`
//!   and `THIRD-PARTY-LICENSES.txt` exist under `/usr/share/licenses/sudo-rs/`.
//! - AcornOS (apk): every package in `/lib/apk/db/installed` has its origin's folder under
//!   `/usr/share/licenses/` or a `none:` line in `/usr/share/licenses/INDEX.txt`; no package is
//!   marked `missing:`; linux-firmware has a `WHENCE`.
//! - LevitateOS (rpm): every `%license` file the rpmdb names exists in the tree.

use anyhow::{Context, Result, bail, ensure};
use distro_contract::profile::PackageBackend;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The release run's link to its system part's tree.
const TREE: &str = "rootfs-source";
const LICENSES: &str = "usr/share/licenses";

pub fn run(distro: &str, dir: Option<PathBuf>) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let variant = distro_contract::load(&root, distro)?;
    let dir = match dir {
        Some(dir) => dir,
        None => crate::tasks::release::newest_release_dir(&root, distro)?,
    };
    let tree = dir.join(TREE);
    ensure!(
        tree.join("usr").is_dir(),
        "{} holds no system tree; give the run directory of a release build with --dir (cargo xtask build release \
         {distro} writes one)",
        tree.display()
    );
    eprintln!("[info] checking the licence files of {}", tree.display());
    let mut problems = Vec::new();
    for file in ["levitate-tools/THIRD-PARTY-LICENSES.txt", "levitate-tools/LICENSE-MIT", "ginux/NOTICE"] {
        if !tree.join(LICENSES).join(file).is_file() {
            problems.push(format!("/{LICENSES}/{file} is missing (install-tools.rhai installs it with recipe)"));
        }
    }
    if tree.join("usr/lib/uutils-coreutils").is_dir() {
        for file in ["uutils-coreutils/LICENSE", "uutils-coreutils/THIRD-PARTY-LICENSES.txt"] {
            if !tree.join(LICENSES).join(file).is_file() {
                problems.push(format!("/{LICENSES}/{file} is missing (core-utilities.rhai installs it)"));
            }
        }
    }
    if fs::symlink_metadata(tree.join("usr/bin/sudo-rs")).is_ok() {
        for file in ["COPYRIGHT", "LICENSE-APACHE", "LICENSE-MIT", "THIRD-PARTY-LICENSES.txt"] {
            if !tree.join(LICENSES).join("sudo-rs").join(file).is_file() {
                problems.push(format!("/{LICENSES}/sudo-rs/{file} is missing (sudo.rhai installs it)"));
            }
        }
    }
    match variant.contract.profile.packages {
        PackageBackend::Apk => apk(&tree, &mut problems)?,
        PackageBackend::Rpm => rpm(&tree, &mut problems)?,
    }
    if !problems.is_empty() {
        for problem in &problems {
            eprintln!("  {problem}");
        }
        bail!(
            "{} licence problems in the {distro} system tree; the lines above name each one. Licence gaps of \
             AcornOS packages are closed in distro/variants/acorn/licence-files.toml (paths or none), then build again",
            problems.len()
        );
    }
    println!("the licence files of {distro} are complete ({})", tree.display());
    Ok(())
}

/// `P:` name to `o:` origin, from apk's installed database.
fn apk_packages(tree: &Path) -> Result<BTreeMap<String, String>> {
    let db = tree.join("lib/apk/db/installed");
    let text = fs::read_to_string(&db).with_context(|| format!("reading {}", db.display()))?;
    let mut packages = BTreeMap::new();
    for block in text.split("\n\n") {
        let field = |key: &str| block.lines().find_map(|l| l.strip_prefix(key)).map(str::to_owned);
        if let Some(name) = field("P:") {
            let origin = field("o:").unwrap_or_else(|| name.clone());
            packages.insert(name, origin);
        }
    }
    ensure!(!packages.is_empty(), "{} lists no package", db.display());
    Ok(packages)
}

fn apk(tree: &Path, problems: &mut Vec<String>) -> Result<()> {
    let licences = tree.join(LICENSES);
    let index_path = licences.join("INDEX.txt");
    let index = fs::read_to_string(&index_path).unwrap_or_default();
    if index.is_empty() {
        problems.push(format!("/{LICENSES}/INDEX.txt is missing or empty"));
    }
    // INDEX.txt: package, origin, licence, place (tab separated).
    let mut places: BTreeMap<&str, &str> = BTreeMap::new();
    for line in index.lines().filter(|l| !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() >= 4 {
            places.insert(fields[0], fields[3]);
        }
    }
    for (package, origin) in apk_packages(tree)? {
        let place = places.get(package.as_str()).copied().unwrap_or("");
        if place.starts_with("missing:") || place.contains("(incomplete:") {
            problems.push(format!("{package} ({origin}): INDEX.txt says {place}"));
        } else if place.starts_with("none:") {
            continue;
        } else if !licences.join(&origin).is_dir() {
            problems.push(format!("{package}: no /{LICENSES}/{origin}/ and no override line in INDEX.txt"));
        }
        if origin == "linux-firmware" && !has_file_named(&licences.join(&origin), "WHENCE")? {
            problems.push(format!("{package}: /{LICENSES}/linux-firmware/ holds no WHENCE"));
        }
    }
    Ok(())
}

fn has_file_named(dir: &Path, name: &str) -> Result<bool> {
    if !dir.is_dir() {
        return Ok(false);
    }
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                stack.push(entry.path());
            } else if entry.file_name() == name {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn rpm(tree: &Path, problems: &mut Vec<String>) -> Result<()> {
    let db = ["usr/lib/sysimage/rpm", "var/lib/rpm"]
        .into_iter()
        .map(|p| tree.join(p))
        .find(|p| p.is_dir())
        .with_context(|| format!("{} has no rpmdb (usr/lib/sysimage/rpm or var/lib/rpm)", tree.display()))?;
    let output = Command::new("rpm")
        .arg("--dbpath")
        .arg(&db)
        .args(["-qa", "--licensefiles", "--qf", ""])
        .output()
        .context("running rpm (install rpm on the build host)")?;
    ensure!(
        output.status.success(),
        "rpm --dbpath {} -qa --licensefiles failed: {}",
        db.display(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let mut count = 0;
    for path in String::from_utf8_lossy(&output.stdout).lines().filter(|l| l.starts_with('/')) {
        count += 1;
        let file = tree.join(path.trim_start_matches('/'));
        if fs::symlink_metadata(&file).is_err() {
            problems.push(format!("{path}: listed as a %license file by the rpmdb, absent from the tree"));
        }
    }
    ensure!(count > 0, "the rpmdb at {} names no %license file", db.display());
    eprintln!("[info] {count} %license files named by the rpmdb");
    Ok(())
}
