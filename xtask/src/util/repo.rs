use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub fn repo_root() -> Result<PathBuf> {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(Path::to_path_buf)
        .context("xtask is expected at <repo>/xtask")
}

/// The program that is running, for starting it again: the same file also after a rebuild
/// has replaced or removed it in `target/`. The path names this process, so that it holds
/// when another program (`timeout`) runs it, and it ends with the process. The program
/// started through it finds itself in the same folder, with ` (deleted)` after its name
/// once the file is gone.
pub fn own_program() -> PathBuf {
    PathBuf::from(format!("/proc/{}/exe", std::process::id()))
}

/// Cargo's target directory for this checkout (`CARGO_TARGET_DIR`, else `<repo>/target`).
pub fn cargo_target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"))
}

/// Build the workspace binary `bin` of `package` with xtask's own profile (debug or
/// release, as xtask was built) and return its path. Recipe, built by the builder,
/// follows the same rule.
pub fn cargo_bin(root: &Path, package: &str, bin: &str) -> Result<PathBuf> {
    let release = !cfg!(debug_assertions);
    let mut build = std::process::Command::new("cargo");
    // Named together with xtask, `package` gets the crate features xtask was just compiled
    // with; alone it gets fewer, and cargo compiles much of the tree a second time.
    build
        .current_dir(root)
        .args(["build", "-q", "-p", package, "-p", "levitate-xtask", "--bin", bin]);
    if release {
        build.arg("--release");
    }
    if !build.status().context("running cargo build")?.success() {
        anyhow::bail!("building {bin} failed");
    }
    Ok(cargo_target_dir(root).join(if release { "release" } else { "debug" }).join(bin))
}
