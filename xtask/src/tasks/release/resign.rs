//! `release resign TAG`: one more signature line on a published release's `release.json.sig`
//! (before a revocation, so its ISO and resumed updates keep verifying), and with `--bridge` a
//! byte copy `bridge.json` signed by the old key alone, for systems that trust only that key.
//! The bytes of `release.json` never change; only `release.json.sig` (and the bridge pair) are
//! uploaded, the one exception to "a release the channel shows is frozen".

use anyhow::{Context, Result, ensure};
use std::fs;
use std::path::PathBuf;

use super::keys::{self, PubKey};
use super::publish;
use super::remote;
use super::signer::{self, Signing};
use super::{SIGNING_FLAGS, SIGNING_VALUED, flag, option, step};

fn asset_url(tag: &str, name: &str) -> String {
    format!("https://github.com/{}/releases/download/{tag}/{name}", remote::REPO)
}

pub fn run(args: &[String]) -> Result<()> {
    let mut valued = vec!["--replace", "--prepare", "--signatures"];
    valued.extend(SIGNING_VALUED);
    let mut flags = vec!["--bridge"];
    flags.extend(SIGNING_FLAGS);
    let (positional, options) = super::parse(args, &valued, &flags)?;
    ensure!(positional.len() == 1, "resign needs the release tag (<os>-<serial>)\n\n{}", super::USAGE);
    let tag = positional[0].clone();
    let replace = option(&options, "--replace").map(str::to_owned);
    let bridge = flag(&options, "--bridge");
    ensure!(!bridge || replace.is_some(), "--bridge keeps the replaced key's line for 1.0 systems; name that key with --replace NAME");
    let prepare = option(&options, "--prepare").map(PathBuf::from);
    let signatures = option(&options, "--signatures").map(PathBuf::from);
    ensure!(!(prepare.is_some() && signatures.is_some()), "--prepare and --signatures are two separate runs");
    let root = crate::util::repo::repo_root()?;
    let scratch = tempfile::tempdir()?;

    let (bytes, old_sig, release_keys) = step(
        "download",
        (|| {
            let bytes = remote::fetch_url(&asset_url(&tag, "release.json"))?
                .with_context(|| format!("{tag} has no release.json"))?;
            let sig = remote::fetch_url(&asset_url(&tag, "release.json.sig"))?
                .with_context(|| format!("{tag} has no release.json.sig"))?;
            let manifest: serde_json::Value = serde_json::from_slice(&bytes).context("release.json is not JSON")?;
            let mut release_keys = keys::from_manifest(&manifest)?;
            if release_keys.is_empty() {
                // A release from before `keys` was recorded: its base says what it trusts.
                eprintln!("[info] {tag}'s manifest names no keys; reading them from its base.tar.zst");
                let seconds = 600 + manifest["base"]["size"].as_u64().unwrap_or(0) / 500_000;
                remote::download(&tag, &["base.tar.zst"], scratch.path(), seconds)?;
                release_keys = keys::from_base(&scratch.path().join("base.tar.zst"))?;
            }
            ensure!(!release_keys.is_empty(), "{tag}'s base trusts no key");
            Ok((bytes, String::from_utf8(sig).context("release.json.sig is not text")?, release_keys))
        })(),
    );

    let work = scratch.path().join("sign");
    let mut signing = None;
    let new_sig = if let Some(dir) = &prepare {
        super::write_file(dir, "release.json", &bytes)?;
        super::write_sums(dir, &["release.json"])?;
        println!(
            "prepared {tag} in {}. On the offline machine run\n  levitate-release-key sign KEY.age {}/release.json\n\
             then bring the folder back and run\n  cargo xtask release resign {tag}{} --signatures {}",
            dir.display(),
            dir.display(),
            replace.as_deref().map(|n| format!(" --replace {n}{}", if bridge { " --bridge" } else { "" })).unwrap_or_default(),
            dir.display()
        );
        return Ok(());
    } else if let Some(dir) = &signatures {
        step(
            "signatures",
            (|| {
                super::check_sums(dir)?;
                ensure!(fs::read(dir.join("release.json"))? == bytes, "{}/release.json is not {tag}'s release.json", dir.display());
                fs::read_to_string(dir.join("release.json.sig")).context("reading the offline signature release.json.sig")
            })(),
        )
    } else {
        let signer = step("signer", Signing::from_options(&options));
        let file = super::write_file(&work, "release.json", &bytes)?;
        step("sign", signer.sign(std::slice::from_ref(&file)).map(|_| ()));
        signing = Some(signer);
        fs::read_to_string(super::sig_path(&file))?
    };

    let (merged, dropped) = step(
        "verify",
        (|| {
            let committed = keys::committed(&root)?;
            let all = keys::union(&committed, &release_keys);
            let new_signers = keys::signers(&release_keys, &bytes, &new_sig);
            ensure!(
                !new_signers.is_empty(),
                "the new signature verifies with none of the keys {tag}'s base trusts ({}); its systems and ISO would \
                 ignore it",
                release_keys.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")
            );
            let (dropped, kept) = match &replace {
                Some(name) => {
                    let key: &PubKey = all.iter().find(|k| &k.name == name).with_context(|| {
                        format!("no key {name} among the committed keys and {tag}'s own keys")
                    })?;
                    let (dropped, kept) = keys::split_lines(key, &bytes, &old_sig);
                    ensure!(!dropped.is_empty(), "{tag}'s release.json.sig has no line by {name}");
                    (dropped, kept)
                }
                None => (Vec::new(), old_sig.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect()),
            };
            let mut lines = kept;
            for line in new_sig.lines().map(str::trim).filter(|l| !l.is_empty()) {
                if !lines.iter().any(|l| l == line) {
                    lines.push(line.to_owned());
                }
            }
            let merged = lines.join("\n") + "\n";
            // 1.0 systems read the bridge release's release.json.sig and accept only one line.
            if let Some((os, serial)) = tag.rsplit_once('-')
                && lines.len() > 1
                && !bridge
                && keys::bridge_serial(&root, os)?.is_some_and(|b| serial.parse::<u64>().ok() == Some(b))
            {
                anyhow::bail!(
                    "{tag} is the bridge release (`Bridge {os}: {serial}` in {}/README.md), and its release.json.sig \
                     would have {} lines; installed 1.0 systems read it and accept only a one-line signature. Pass \
                     --replace NAME --bridge, so the new line replaces NAME's and bridge.json keeps NAME's line alone \
                     for 1.0 systems",
                    keys::KEYS_DIR,
                    lines.len()
                );
            }
            let revoked = publish::current_revoked(&root)?;
            let good: Vec<&PubKey> = keys::signers(&release_keys, &bytes, &merged)
                .into_iter()
                .filter(|k| !revoked.iter().any(|r| r.raw == k.raw))
                .collect();
            ensure!(!good.is_empty(), "the new release.json.sig verifies with no key of {tag} that is not withdrawn");
            eprintln!(
                "[info] release.json.sig of {tag} will verify with: {}",
                good.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")
            );
            Ok((merged, dropped))
        })(),
    );

    step("token", signer::use_publish_token(&options, signing.as_ref()));
    step(
        "upload",
        (|| {
            let upload = scratch.path().join("upload");
            let sig = super::write_file(&upload, "release.json.sig", merged.as_bytes())?;
            remote::upload(&tag, &sig)?;
            if bridge {
                let bridge = super::write_file(&upload, "bridge.json", &bytes)?;
                let bridge_sig = super::write_file(&upload, "bridge.json.sig", (dropped.join("\n") + "\n").as_bytes())?;
                remote::upload(&tag, &bridge)?;
                remote::upload(&tag, &bridge_sig)?;
            }
            Ok(())
        })(),
    );
    step(
        "read back",
        (|| {
            let got = remote::fetch_url(&asset_url(&tag, "release.json.sig"))?.context("release.json.sig is gone")?;
            ensure!(got == merged.as_bytes(), "{tag}'s release.json.sig does not hold the uploaded lines yet; run resign again");
            if bridge {
                let got = remote::fetch_url(&asset_url(&tag, "bridge.json"))?.context("bridge.json is missing")?;
                ensure!(got == bytes, "{tag}'s bridge.json is not a byte copy of release.json");
            }
            Ok(())
        })(),
    );
    println!("re-signed {tag}{}", if bridge { " and published bridge.json" } else { "" });
    Ok(())
}
