//! Records the commit the signer is built from, for `levitate-release-key --version`: the
//! owner compares it with the reviewed commit before installing the binary.

use std::path::Path;
use std::process::Command;

fn git(dir: &str, args: &[&str]) -> Option<String> {
    let output = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".into());
    println!("cargo:rerun-if-changed=src");
    let commit = match git(&dir, &["rev-parse", "HEAD"]) {
        Some(commit) => {
            if let Some(git_dir) = git(&dir, &["rev-parse", "--absolute-git-dir"]) {
                for file in ["HEAD", "index"] {
                    let path = Path::new(&git_dir).join(file);
                    if path.exists() {
                        println!("cargo:rerun-if-changed={}", path.display());
                    }
                }
            }
            let dirty = git(&dir, &["status", "--porcelain", "--untracked-files=no", "--", "."])
                .is_some_and(|s| !s.is_empty());
            if dirty {
                format!("{commit} (with uncommitted changes in tools/release-key)")
            } else {
                commit
            }
        }
        None => "unknown (built outside a git checkout)".into(),
    };
    println!("cargo:rustc-env=RELEASE_KEY_COMMIT={commit}");
}
