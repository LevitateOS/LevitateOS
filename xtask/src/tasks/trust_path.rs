//! The trust-path check (docs/production-readiness-designs/03-security-update-process.md):
//! before a release is published, its signed `release.json` must verify against the release
//! keys that the oldest systems still in use trust, or they refuse the update.
//!
//! An installed system trusts the keys its base carries, `usr/share/levitate/release-keys/*.pub`
//! (recupdate's `DEFAULT_KEYS_DIR`). The systems that matter are those on serial 1, the first
//! release, which may never have updated, and those on the serial the public channel names now.
//! For each, the check downloads that published release's `base.tar.zst` once into
//! `.artifacts/releases-cache/` (checked against the committed production keys, see
//! `install_tests::release_cache`), reads the keys out of it and verifies the new signature.
//!
//! The override for a serial whose systems are meant to lose the path (a key withdrawn on
//! purpose; docs/release-keys.md) is `--break-trust-of <serial>`: the check still runs and says
//! what it found, and does not fail on that serial.
//!
//! It checks `release.json` and the channel file `stable.json` (each `.sig` line by line; any
//! line from a trusted key is enough, except that serial 1's recupdate reads only a signature
//! file of exactly one line). `release publish` runs it after its sign and verify steps, before
//! any upload; `cargo xtask check trust-path <distro> --dir <release folder>` runs it by hand.

use anyhow::{Context, Result, bail, ensure};
use install_tests::release_cache::{self, Want};
use std::fs;
use std::path::Path;
use std::process::Command;

/// Where an installed system's base keeps the release keys it trusts.
const BASE_KEYS_DIR: &str = "usr/share/levitate/release-keys";

/// What one signed file of the release folder is checked as.
struct Signed {
    name: &'static str,
    bytes: Vec<u8>,
    /// The signature file's lines, blank ones left out.
    lines: Vec<String>,
}

impl Signed {
    fn read(dir: &Path, name: &'static str) -> Result<Self> {
        let path = dir.join(name);
        let sig_path = dir.join(format!("{name}.sig"));
        let bytes = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        let text = fs::read_to_string(&sig_path)
            .with_context(|| format!("reading {}; the trust path is checked after the release is signed", sig_path.display()))?;
        let lines: Vec<String> = text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
        ensure!(!lines.is_empty(), "{} has no signature line", sig_path.display());
        Ok(Self { name, bytes, lines })
    }

    /// Whether systems trusting `keys` accept it. `one_line`: those systems read only a
    /// signature file of exactly one line (recupdate of serial 1).
    fn accepted_by(&self, keys: &[ed25519_dalek::VerifyingKey], one_line: bool) -> Result<std::result::Result<(), String>> {
        if one_line && self.lines.len() != 1 {
            return Ok(Err(format!(
                "{}.sig has {} lines and these systems read only a signature file of one line",
                self.name,
                self.lines.len()
            )));
        }
        for line in &self.lines {
            if release_cache::signed_by(keys, &self.bytes, line.as_bytes())? {
                return Ok(Ok(()));
            }
        }
        Ok(Err(format!("no line of {}.sig verifies with the {} key(s) these systems trust", self.name, keys.len())))
    }
}

/// Check that the signed files of the release folder `dir` verify against the keys of serial
/// 1's base and of the base of the serial the channel names: `release.json` always, and
/// `stable.json` (the channel file `release publish` pushes) when `with_channel` or when it is
/// there. Returns one line per serial.
pub fn check(root: &Path, os_id: &str, dir: &Path, break_trust_of: &[u64], with_channel: bool) -> Result<String> {
    let release = Signed::read(dir, release_cache::MANIFEST)?;
    let mut signed = vec![release];
    if with_channel || dir.join("stable.json").exists() {
        signed.push(Signed::read(dir, "stable.json")?);
    }
    let manifest: serde_json::Value = serde_json::from_slice(&signed[0].bytes)
        .with_context(|| format!("{} is not JSON", dir.join(release_cache::MANIFEST).display()))?;
    let serial = manifest["serial"].as_u64().with_context(|| format!("{} has no serial", dir.join(release_cache::MANIFEST).display()))?;
    if serial <= 1 {
        return Ok(format!("serial {serial} is the first release of {os_id}: no earlier systems to check"));
    }
    let mut lines = Vec::new();
    let mut serials = vec![1];
    match release_cache::channel_serial(root, os_id) {
        Ok(channel) => serials.push(channel),
        Err(error) => {
            let warning = format!(
                "warning: the public channel of {os_id} could not be read ({error:#}); only the systems on serial 1 were checked, not those on the serial the channel names. \
                 Way forward: run `cargo xtask check trust-path {os_id} --dir <the release folder>` again once the channel can be read"
            );
            eprintln!("{warning}");
            lines.push(warning);
        }
    }
    serials.sort_unstable();
    serials.dedup();
    let mut checked = 0;
    let mut broken = Vec::new();
    for from in serials.into_iter().filter(|s| *s < serial) {
        let published = release_cache::fetch(root, os_id, from, Want { install: false, base: true })?;
        let keys_dir = tempfile::Builder::new().prefix("trust-path-").tempdir()?;
        extract_keys(&published.file("base")?, keys_dir.path())?;
        let found = keys_dir.path().join(BASE_KEYS_DIR);
        let keys = release_cache::keys_in(&found).with_context(|| {
            format!("{os_id}-{from}'s base carries no release key in /{BASE_KEYS_DIR}, so its systems refuse every update")
        })?;
        checked += 1;
        let mut refusals = Vec::new();
        for file in &signed {
            if let Err(why) = file.accepted_by(&keys, from == 1)? {
                refusals.push(why);
            }
        }
        let names = signed.iter().map(|f| f.name).collect::<Vec<_>>().join(" and ");
        match (refusals.is_empty(), break_trust_of.contains(&from)) {
            (true, _) => lines.push(format!("{os_id}-{from} ({}) accepts {names} of serial {serial}", published.version)),
            (false, true) => lines.push(format!(
                "{os_id}-{from} ({}) does NOT accept serial {serial} ({}); --break-trust-of {from} accepts that: its systems cannot update to it",
                published.version,
                refusals.join("; ")
            )),
            (false, false) => broken.push(format!("{os_id}-{from} ({}): {}", published.version, refusals.join("; "))),
        }
    }
    if !broken.is_empty() {
        bail!(
            "systems in use would refuse serial {serial}:\n  {}\nWay forward: sign with a key those bases carry, one line for serial 1 (docs/release-keys.md), or, when those systems are meant to \
             lose the update path, pass --break-trust-of <serial> for each and say so in the release notes",
            broken.join("\n  ")
        );
    }
    ensure!(checked > 0, "no published release of {os_id} is below serial {serial}; nothing to check");
    Ok(lines.join("\n"))
}

/// Extract the release keys of a base archive into `dest`.
fn extract_keys(base: &Path, dest: &Path) -> Result<()> {
    let listing = Command::new("tar")
        .args(["--zstd", "-tf"])
        .arg(base)
        .output()
        .context("running tar on the host (it needs zstd support)")?;
    ensure!(listing.status.success(), "listing {} failed: {}", base.display(), String::from_utf8_lossy(&listing.stderr));
    let members: Vec<String> = String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter(|e| {
            let rel = e.trim_start_matches("./");
            rel.starts_with(&format!("{BASE_KEYS_DIR}/")) && rel.ends_with(".pub")
        })
        .map(str::to_owned)
        .collect();
    if members.is_empty() {
        return Ok(());
    }
    let status = Command::new("tar")
        .args(["--zstd", "-xf"])
        .arg(base)
        .arg("-C")
        .arg(dest)
        .args(&members)
        .status()
        .context("running tar on the host")?;
    ensure!(status.success(), "extracting the release keys from {} failed ({status})", base.display());
    // A base written as ./usr/... lands at the same place.
    Ok(())
}
