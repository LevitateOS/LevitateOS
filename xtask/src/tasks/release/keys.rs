//! Public-key work only: xtask never reads a private key (the installed signer does).
//!
//! A key's role is in its name: `<name>.root` is a root key, any other name a release key
//! (docs/release-keys.md). A `.sig` holds one base64 signature per line; it verifies when one
//! line verifies with one of the keys.

use anyhow::{Context, Result, bail, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{Value, json};
use std::fs;
use std::io::Read;
use std::path::Path;

/// Where the repository keeps the public keys every image trusts.
pub const KEYS_DIR: &str = "distro/keys/release";
/// The folder of the keys inside a base tree (and `base.tar.zst`).
pub const BASE_KEYS_DIR: &str = "usr/share/levitate/release-keys";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PubKey {
    pub name: String,
    pub raw: [u8; 32],
}

impl PubKey {
    pub fn root(&self) -> bool {
        self.name.ends_with(".root")
    }

    pub fn role(&self) -> &'static str {
        if self.root() { "root" } else { "release" }
    }

    pub fn b64(&self) -> String {
        STANDARD.encode(self.raw)
    }

    pub fn parse(name: &str, text: &str) -> Result<Self> {
        let raw = STANDARD
            .decode(text.trim())
            .with_context(|| format!("the key {name} is not base64"))?;
        let raw: [u8; 32] = raw
            .try_into()
            .map_err(|_| anyhow::anyhow!("the key {name} is not 32 bytes"))?;
        VerifyingKey::from_bytes(&raw).with_context(|| format!("the key {name} is not an Ed25519 public key"))?;
        Ok(Self { name: name.to_owned(), raw })
    }

    fn verifies(&self, bytes: &[u8], sig: &[u8; 64]) -> bool {
        VerifyingKey::from_bytes(&self.raw)
            .map(|key| key.verify_strict(bytes, &Signature::from_bytes(sig)).is_ok())
            .unwrap_or(false)
    }

    /// The manifest's `keys` entry.
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "role": self.role(), "key": self.b64() })
    }
}

/// Where the list of withdrawn keys lies beside the keys that count.
pub fn folder(root: &Path) -> std::path::PathBuf {
    match super::remote::trial() {
        Some(dir) => dir.join("keys"),
        None => root.join(KEYS_DIR),
    }
}

/// The public keys committed in `distro/keys/release/`: `git ls-files` only, so an
/// untracked `.pub` left in the folder is never read as a committed key.
pub fn committed(root: &Path) -> Result<Vec<PubKey>> {
    if let Some(dir) = super::remote::trial() {
        let mut keys = Vec::new();
        for item in fs::read_dir(dir.join("keys")).with_context(|| format!("reading {}/keys", dir.display()))? {
            let path = item?.path();
            if path.extension().is_some_and(|end| end == "pub") {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                keys.push(PubKey::parse(&name, &fs::read_to_string(&path)?)?);
            }
        }
        keys.sort_by(|a, b| a.name.cmp(&b.name));
        return Ok(keys);
    }
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--cached", "--", KEYS_DIR])
        .output()
        .context("running git ls-files for the release keys")?;
    ensure!(
        output.status.success(),
        "git ls-files for {KEYS_DIR} failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let prefix = format!("{KEYS_DIR}/");
    let mut keys = Vec::new();
    for entry in output.stdout.split(|b| *b == 0) {
        let path = match std::str::from_utf8(entry).ok().filter(|p| !p.is_empty()) {
            Some(path) => path,
            None => continue,
        };
        let Some(name) = path.strip_prefix(&prefix) else {
            continue;
        };
        if name.contains('/') {
            continue;
        }
        let Some(name) = name.strip_suffix(".pub") else {
            continue;
        };
        // The tracked file must still be a regular file on disk.
        let disk = root.join(KEYS_DIR).join(format!("{name}.pub"));
        ensure!(
            std::fs::symlink_metadata(&disk)
                .with_context(|| format!("reading {}", disk.display()))?
                .is_file(),
            "{} is tracked but is not a regular file on disk",
            disk.display()
        );
        let text = fs::read_to_string(&disk).with_context(|| format!("reading {}", disk.display()))?;
        keys.push(PubKey::parse(name, &text)?);
    }
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    ensure!(!keys.is_empty(), "no public key in {}", root.join(KEYS_DIR).display());
    Ok(keys)
}

/// The keys a manifest's `keys` field names (empty when it has none: releases before it).
pub fn from_manifest(manifest: &Value) -> Result<Vec<PubKey>> {
    let mut keys = Vec::new();
    for entry in manifest["keys"].as_array().into_iter().flatten() {
        let name = entry["name"].as_str().context("a `keys` entry has no name")?;
        let key = entry["key"].as_str().context("a `keys` entry has no key")?;
        keys.push(PubKey::parse(name, key)?);
    }
    Ok(keys)
}

/// The keys `base.tar.zst` trusts: every `*.pub` in its key folder.
pub fn from_base(base: &Path) -> Result<Vec<PubKey>> {
    let file = fs::File::open(base).with_context(|| format!("opening {}", base.display()))?;
    let decoder = zstd::stream::read::Decoder::new(file).with_context(|| format!("reading {}", base.display()))?;
    let mut archive = tar::Archive::new(decoder);
    let mut keys = Vec::new();
    for entry in archive.entries().with_context(|| format!("reading {}", base.display()))? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().into_owned();
        let path = path.trim_start_matches("./");
        let Some(file) = path.strip_prefix(BASE_KEYS_DIR).and_then(|p| p.strip_prefix('/')) else {
            continue;
        };
        let Some(name) = file.strip_suffix(".pub").filter(|n| !n.contains('/')) else {
            continue;
        };
        let mut text = String::new();
        entry.read_to_string(&mut text)?;
        keys.push(PubKey::parse(name, &text).with_context(|| format!("{path} in {}", base.display()))?);
    }
    keys.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(keys)
}

/// The signature lines of a `.sig` text.
pub fn sig_lines(sig_text: &str) -> Result<Vec<[u8; 64]>> {
    let mut lines = Vec::new();
    for line in sig_text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let raw = STANDARD.decode(line).context("a signature line is not base64")?;
        lines.push(
            raw.try_into()
                .map_err(|_| anyhow::anyhow!("a signature line is not 64 bytes"))?,
        );
    }
    ensure!(!lines.is_empty(), "the signature file is empty");
    Ok(lines)
}

/// The key that verifies `bytes` with one of the lines of `sig_text`, from `keys`.
pub fn signer<'a>(keys: &'a [PubKey], bytes: &[u8], sig_text: &str) -> Option<&'a PubKey> {
    let lines = sig_lines(sig_text).ok()?;
    lines.iter().find_map(|sig| keys.iter().find(|k| k.verifies(bytes, sig)))
}

/// Every key of `keys` that verifies one line of `sig_text`.
pub fn signers<'a>(keys: &'a [PubKey], bytes: &[u8], sig_text: &str) -> Vec<&'a PubKey> {
    let Ok(lines) = sig_lines(sig_text) else { return Vec::new() };
    keys.iter().filter(|k| lines.iter().any(|sig| k.verifies(bytes, sig))).collect()
}

/// The lines of `sig_text` that verify with `key`, and the others, as text lines.
pub fn split_lines(key: &PubKey, bytes: &[u8], sig_text: &str) -> (Vec<String>, Vec<String>) {
    let mut by_key = Vec::new();
    let mut others = Vec::new();
    for line in sig_text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let verifies = STANDARD
            .decode(line)
            .ok()
            .and_then(|raw| <[u8; 64]>::try_from(raw).ok())
            .is_some_and(|sig| key.verifies(bytes, &sig));
        if verifies { by_key.push(line.to_owned()) } else { others.push(line.to_owned()) }
    }
    (by_key, others)
}

/// Merge `a` and `b` (key lists), keeping the first of equal keys.
pub fn union(a: &[PubKey], b: &[PubKey]) -> Vec<PubKey> {
    let mut out = a.to_vec();
    for key in b {
        if !out.iter().any(|k| k.raw == key.raw) {
            out.push(key.clone());
        }
    }
    out
}

/// The withdrawn keys of a revocation list (`revoked.json`): name and raw key.
/// A file whose kind is not "revoked" (such as a release manifest) is refused: without this,
/// a root-signed release served as `revoked.json` would parse as a list.
pub fn revoked_entries(list: &Value) -> Result<Vec<PubKey>> {
    ensure!(
        list["kind"] == "revoked",
        "not a list of withdrawn keys (its kind is not \"revoked\"); a release manifest is not a revocation list"
    );
    let mut out = Vec::new();
    for entry in list["revoked"].as_array().into_iter().flatten() {
        let name = entry["name"].as_str().context("a revoked entry has no name")?;
        let key = entry["key"].as_str().context("a revoked entry has no key")?;
        out.push(PubKey::parse(name, key)?);
    }
    Ok(out)
}

/// The cut-off date of `2026-11` (or whichever key is being retired), when
/// `distro/keys/release/README.md` sets it with a line `Cut-off: YYYY-MM-DD`.
pub fn cutoff(root: &Path) -> Result<Option<String>> {
    let path = root.join(KEYS_DIR).join("README.md");
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    Ok(readme_field(&text, "Cut-off:"))
}

/// The bridge release's serial of `os` (`Bridge <os>: <serial>` in the README).
pub fn bridge_serial(root: &Path, os: &str) -> Result<Option<u64>> {
    let path = root.join(KEYS_DIR).join("README.md");
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    match readme_field(&text, &format!("Bridge {os}:")) {
        Some(value) => Ok(Some(value.parse().with_context(|| {
            format!("{}: `Bridge {os}:` is not a serial", path.display())
        })?)),
        None => Ok(None),
    }
}

fn readme_field(text: &str, prefix: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix(prefix))
        .map(|v| v.trim().trim_matches('`').to_owned())
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("not set"))
}

/// Refuse a signature file of more than one line for a file 1.0 systems read, before the
/// cut-off is set.
pub fn require_one_line_before_cutoff(root: &Path, sig_text: &str, what: &str) -> Result<()> {
    let lines = sig_lines(sig_text)?.len();
    if lines > 1 && cutoff(root)?.is_none() {
        bail!(
            "{what} has {lines} signature lines; installed 1.0 systems read only a one-line signature, so \
             the channel keeps one line until the cut-off date is set in {KEYS_DIR}/README.md (`Cut-off: \
             YYYY-MM-DD`)"
        );
    }
    Ok(())
}
