//! `release revoke`: the root-signed list of withdrawn release keys, `channels/revoked.json`.
//!
//! `--add NAME` writes the next unsigned list into the current folder (the root key signs it
//! offline); it refuses while a release on offer has no signature by another key, because
//! withdrawing that key would stop its ISO and its resumed updates; the same for the list of
//! program updates. `--publish FILE` pushes a
//! signed list, copies it into `distro/keys/release/` as the next base's floor, and reads it
//! back; it refuses while a release on offer trusts no root key that verifies the list, because
//! systems on that release cannot apply it.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use super::keys::{self, PubKey};
use super::programs;
use super::remote;
use super::signer;
use super::{option, options_all, step, time};

const LIST_PATH: &str = "channels/revoked.json";

pub fn run(args: &[String]) -> Result<()> {
    let (positional, options) = super::parse(
        args,
        &["--add", "--reason", "--public", "--leave-unsigned", "--publish", "--token", "--signer", "--allow-unreached"],
        &[],
    )?;
    ensure!(positional.is_empty(), "{}", super::USAGE);
    let root = crate::util::repo::repo_root()?;
    match (option(&options, "--add"), option(&options, "--publish")) {
        (Some(name), None) => add(&root, name, &options),
        (None, Some(file)) => publish(&root, Path::new(file), &options),
        _ => bail!("revoke takes --add NAME or --publish FILE\n\n{}", super::USAGE),
    }
}

fn published_list() -> Result<Option<Value>> {
    match remote::repo_file(LIST_PATH)? {
        Some(bytes) => Ok(Some(serde_json::from_slice(&bytes).context("channels/revoked.json is not JSON")?)),
        None => Ok(None),
    }
}

fn add(root: &Path, name: &str, options: &super::Options) -> Result<()> {
    ensure!(
        !name.ends_with(".root"),
        "{name} is a root key; the list never withdraws a root key (recupdate ignores such an entry). A root key \
         changes only through a release"
    );
    let key = match option(options, "--public") {
        Some(b64) => PubKey::parse(name, b64)?,
        None => keys::committed(root)?
            .into_iter()
            .find(|k| k.name == name)
            .with_context(|| {
                format!("{} has no {name}.pub; pass its public key with --public KEY (from its paper sheet or git history)", keys::KEYS_DIR)
            })?,
    };
    let current = published_list()?;
    let serial = current.as_ref().and_then(|l| l["serial"].as_u64()).unwrap_or(0) + 1;
    let mut entries: Vec<Value> = current
        .as_ref()
        .and_then(|l| l["revoked"].as_array().cloned())
        .unwrap_or_default();
    ensure!(
        !entries.iter().any(|e| e["key"].as_str() == Some(key.b64().as_str())),
        "{name} is already in the published list"
    );

    let leave: Vec<&str> = options_all(options, "--leave-unsigned");
    let unsigned = step(
        "releases on offer",
        (|| {
            let committed = keys::committed(root)?;
            let mut unsigned = Vec::new();
            for tag in remote::tags()? {
                let url = |file: &str| format!("https://github.com/{}/releases/download/{tag}/{file}", remote::REPO);
                let (Some(bytes), Some(sig)) = (remote::fetch_url(&url("release.json"))?, remote::fetch_url(&url("release.json.sig"))?) else {
                    eprintln!("[info] {tag} has no signed release.json; skipped");
                    continue;
                };
                let manifest: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                let candidates = keys::union(&committed, &keys::from_manifest(&manifest).unwrap_or_default());
                let others: Vec<&PubKey> = keys::signers(&candidates, &bytes, &String::from_utf8_lossy(&sig))
                    .into_iter()
                    .filter(|k| k.raw != key.raw)
                    .collect();
                if others.is_empty() {
                    if leave.contains(&tag.as_str()) {
                        eprintln!("[warn] {tag} is signed by {name} alone; left so because of --leave-unsigned {tag}");
                    } else {
                        unsigned.push(tag);
                    }
                }
            }
            // A list of program updates signed by this key alone would count for nothing.
            for os in super::OSES {
                let Some(list) = programs::read(os)? else { continue };
                let tag = format!("{os}{}", programs::TAG);
                if keys::signers(&committed, &list.bytes, &list.sig).into_iter().any(|k| k.raw != key.raw) {
                    continue;
                }
                if leave.contains(&tag.as_str()) {
                    eprintln!("[warn] the list of program updates of {os} is signed by {name} alone; left so because of --leave-unsigned {tag}");
                } else {
                    unsigned.push(tag);
                }
            }
            Ok(unsigned)
        })(),
    );
    if !unsigned.is_empty() {
        bail!(
            "these releases and lists of program updates are signed by {name} alone: {}. Withdrawing {name} now would stop their ISOs, resumed \
             updates and program updates. Re-sign each first with `cargo xtask release resign <tag>` (offline with the root key: \
             --prepare / --signatures), or pass --leave-unsigned <tag> for a release whose base trusts only {name}",
            unsigned.join(", ")
        );
    }
    entries.push(json!({
        "name": name,
        "key": key.b64(),
        "reason": option(options, "--reason").unwrap_or(""),
    }));
    let list = json!({
        "kind": "revoked",
        "schema": 1,
        "serial": serial,
        "date": time::format(time::now()),
        "revoked": entries,
    });
    let out = PathBuf::from("revoked.json");
    ensure!(!out.exists(), "{} exists in this folder; move it away first", out.display());
    fs::write(&out, super::manifest_bytes(&list)?)?;
    println!(
        "wrote the unsigned {} (serial {serial}). Sign it with the root key on the offline machine:\n  \
         levitate-release-key sign <root>.age revoked.json\nthen publish it here:\n  cargo xtask release revoke --publish revoked.json",
        out.display()
    );
    Ok(())
}

fn verify_list(root: &Path, bytes: &[u8], sig: &str, what: &str) -> Result<String> {
    let roots: Vec<PubKey> = keys::committed(root)?.into_iter().filter(PubKey::root).collect();
    ensure!(!roots.is_empty(), "{} has no root key (*.root.pub); only a root key signs the list", keys::KEYS_DIR);
    let signer = keys::signer(&roots, bytes, sig)
        .with_context(|| format!("{what} is not signed by a committed root key ({})", roots.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")))?;
    Ok(signer.name.clone())
}

fn publish(root: &Path, file: &Path, options: &super::Options) -> Result<()> {
    let bytes = fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    let sig_file = super::sig_path(file);
    let sig = fs::read_to_string(&sig_file).with_context(|| format!("reading {}", sig_file.display()))?;
    let list: Value = step(
        "verify",
        (|| {
            let signer = verify_list(root, &bytes, &sig, &file.display().to_string())?;
            let list: Value = serde_json::from_slice(&bytes).with_context(|| format!("{} is not JSON", file.display()))?;
            ensure!(list["kind"] == "revoked", "{} is not a list of withdrawn keys (its kind is not \"revoked\"); a release manifest is not a revocation list", file.display());
            ensure!(list["schema"] == 1, "{} must have \"schema\": 1", file.display());
            let serial = list["serial"].as_u64().context("the list has no serial")?;
            keys::revoked_entries(&list)?;
            if let Some(current) = published_list()? {
                let old = current["serial"].as_u64().unwrap_or(0);
                ensure!(serial > old, "the published list is serial {old}; this one is {serial}, it must be higher");
            }
            eprintln!("[info] {} is signed by the root key {signer}", file.display());
            Ok(list)
        })(),
    );
    let allowed: Vec<&str> = options_all(options, "--allow-unreached");
    let unreached = step(
        "releases reached",
        (|| {
            let mut unreached = Vec::new();
            for tag in remote::tags()? {
                let url = format!("https://github.com/{}/releases/download/{tag}/release.json", remote::REPO);
                let Some(manifest) = remote::fetch_url(&url)? else {
                    eprintln!("[info] {tag} has no release.json; skipped");
                    continue;
                };
                let manifest: Value = serde_json::from_slice(&manifest).unwrap_or(Value::Null);
                let roots: Vec<PubKey> =
                    keys::from_manifest(&manifest).unwrap_or_default().into_iter().filter(PubKey::root).collect();
                if keys::signer(&roots, &bytes, &sig).is_none() {
                    if allowed.contains(&tag.as_str()) {
                        eprintln!("[warn] {tag} trusts no root key that signed this list; its systems will not apply it (--allow-unreached {tag})");
                    } else {
                        unreached.push(tag);
                    }
                }
            }
            Ok(unreached)
        })(),
    );
    if !unreached.is_empty() {
        bail!(
            "these releases trust no root key that signed this list: {}. Systems on them cannot check the list, so \
             the keys it withdraws stay trusted there until they update to a release whose base carries the root key. \
             Publish a release with the root key first, or pass --allow-unreached <tag> for each release you accept \
             this for",
            unreached.join(", ")
        );
    }
    step("token", signer::use_publish_token(options, None));
    step(
        "channel",
        (|| {
            let clone = remote::clone()?;
            let folder = clone.dir.join("channels");
            fs::create_dir_all(&folder)?;
            fs::write(folder.join("revoked.json"), &bytes)?;
            fs::write(folder.join("revoked.json.sig"), &sig)?;
            if !clone.commit_and_push(&["channels"], &format!("Withdrawn release keys: serial {}", list["serial"]))? {
                eprintln!("[info] the repository already holds this list");
            }
            Ok(())
        })(),
    );
    step(
        "floor",
        (|| {
            let dir = keys::folder(root);
            fs::write(dir.join("revoked.json"), &bytes)?;
            fs::write(dir.join("revoked.json.sig"), &sig)?;
            eprintln!("[info] copied the list into {} for the next base; commit it", dir.display());
            Ok(())
        })(),
    );
    step(
        "read back",
        (|| {
            let url = remote::raw_url(LIST_PATH);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
            loop {
                if let (Some(got), Some(got_sig)) = (remote::fetch_url(&url)?, remote::fetch_url(&format!("{url}.sig"))?)
                    && got == bytes
                {
                    verify_list(root, &got, &String::from_utf8_lossy(&got_sig), &url)?;
                    return Ok(());
                }
                if std::time::Instant::now() > deadline {
                    bail!("{url} does not serve the new list after 5 minutes; check it later with `cargo xtask release status`");
                }
                std::thread::sleep(std::time::Duration::from_secs(15));
            }
        })(),
    );
    println!("published the list of withdrawn keys, serial {}", list["serial"]);
    Ok(())
}
