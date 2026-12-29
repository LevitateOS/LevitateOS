//! `release withdraw <os> <serial> --assets iso,boot`: delete an old release's ISO and
//! `boot.tar.zst` once the channel names a newer serial (D13 of
//! docs/production-readiness-designs/04-source-and-licence-compliance.md). Each new download of
//! those files is a new distribution of what they carry (1.0's initramfs busybox, whose build
//! config is not held). `release.json`, its signature, the source lists, `base.tar.zst`,
//! `recipes.tar.zst` and the parts stay, so the signature chain and the source record still check.
//! No update path fetches an older release's boot part: `recupdate fetch` downloads the release
//! the channel names.

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::path::Path;

use super::keys;
use super::programs;
use super::publish;
use super::remote;
use super::{flag, option, parse, step};

/// What `--assets` may name, and the manifest member of each.
const KINDS: [(&str, &str); 2] = [("iso", "iso"), ("boot", "boot")];
/// The first words of the pointer line, so a second run finds it.
pub(super) const WITHDRAWN: &str = "**Withdrawn:**";
pub(super) const KEPT: &str = "**Assets kept:**";

pub fn run(args: &[String]) -> Result<()> {
    let (positional, options) = parse(args, &["--assets", "--keep-assets", "--token", "--signer"], &["--dry-run"])?;
    ensure!(positional.len() == 2, "{}", super::USAGE);
    let os = positional[0].as_str();
    ensure!(super::OSES.contains(&os), "unknown system {os:?}; the systems are levitateos, acornos, emberos and bloodloss");
    let serial: u64 = positional[1].parse().with_context(|| format!("{}: give a published serial number", positional[1]))?;
    let tag = format!("{os}-{serial}");
    let dry_run = flag(&options, "--dry-run");
    let kinds: Vec<&str> = option(&options, "--assets")
        .context("--assets iso,boot names what to withdraw")?
        .split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .collect();
    for kind in &kinds {
        ensure!(
            KINDS.iter().any(|(k, _)| k == kind),
            "--assets {kind}: only iso and boot are withdrawn; everything else of a release stays"
        );
    }
    ensure!(!kinds.is_empty(), "--assets names nothing; give iso,boot");

    let root = crate::util::repo::repo_root()?;
    // The serial systems are offered, from the channel file verified with the committed keys.
    let newest = step(
        "channel",
        (|| {
            let current = publish::current_channel(os)?.with_context(|| {
                format!("{} has no channel of {os}; without it nothing says a newer release is on offer", remote::REPO)
            })?;
            by_us(&root, &current.bytes, &current.sig, &publish::channel_path(os))?;
            Ok(current.serial())
        })(),
    );
    let newest_tag = format!("{os}-{newest}");
    let newest_url = format!("https://github.com/{}/releases/tag/{newest_tag}", remote::REPO);

    if let Some(reason) = option(&options, "--keep-assets") {
        ensure!(!reason.trim().is_empty(), "--keep-assets needs a reason");
        let line = format!("{KEPT} the {} of this release stay available: {reason}", names_of(&kinds));
        if dry_run {
            println!("dry run: would delete nothing and put at the top of the notes of {tag}:\n  {line}");
            return Ok(());
        }
        step("token", super::signer::use_publish_token(&options, None));
        step("release notes", prepend(&tag, &line));
        println!("kept every asset of {tag}; its notes now say why");
        return Ok(());
    }

    step("serial", (|| {
        ensure!(
            newest > serial,
            "channels/{os}/stable.json still names serial {newest}; systems are offered {tag}, so its assets stay. \
             Publish a newer release first, or pass --keep-assets \"<reason>\""
        );
        if let Some(list) = programs::current(&root, os)? {
            ensure!(
                list.value["serial"].as_u64() >= Some(newest),
                "{} is still of serial {}, and the channel is at {newest}; look at what happened before withdrawing anything",
                programs::path(os),
                list.value["serial"]
            );
        }
        Ok(())
    })());

    let names = step("assets", (|| {
        // The release's own manifest, verified with the committed keys, names the files.
        let url = |file: &str| format!("https://github.com/{}/releases/download/{tag}/{file}", remote::REPO);
        let read = |file: &str| remote::fetch_url(&url(file))?.with_context(|| format!("{} does not exist", url(file)));
        let bytes = read("release.json")?;
        by_us(&root, &bytes, &String::from_utf8_lossy(&read("release.json.sig")?), &format!("{tag}'s release.json"))?;
        let manifest: Value = serde_json::from_slice(&bytes).with_context(|| format!("{tag}'s release.json is not JSON"))?;
        let mut names = Vec::new();
        for kind in &kinds {
            let member = KINDS.iter().find(|(k, _)| k == kind).map(|(_, m)| *m).unwrap_or(*kind);
            let url = manifest[member]["url"].as_str().with_context(|| format!("{tag}'s release.json has no {member}.url"))?;
            let name = url.rsplit('/').next().unwrap_or(url).to_owned();
            ensure!(
                name.ends_with(".iso") || name == "boot.tar.zst",
                "{tag}'s release.json names {name} as its {member}; withdraw deletes only the ISO and boot.tar.zst"
            );
            names.push(name);
        }
        Ok(names)
    })());
    let line = format!(
        "{WITHDRAWN} the {} of this release were removed; download the newest release, {newest_tag}: {newest_url}. \
         release.json, its signature, the source lists, base.tar.zst, recipes.tar.zst and the parts stay.",
        names.join(" and ")
    );
    if dry_run {
        let assets = remote::assets(&tag)?.with_context(|| format!("{} has no release {tag}", remote::REPO))?;
        println!("dry run: nothing changed. It would delete from {} {tag}:", remote::REPO);
        for name in &names {
            match assets.iter().find(|a| &a.name == name) {
                Some(asset) => println!("  {name} ({} bytes)", asset.size),
                None => println!("  {name}: not an asset any more (withdrawn before); nothing to delete"),
            }
        }
        println!("and put at the top of its notes (replacing an earlier withdrawn or kept line):\n  {line}");
        return Ok(());
    }
    step("token", super::signer::use_publish_token(&options, None));
    let deleted = step("delete", (|| {
        let assets = remote::assets(&tag)?.with_context(|| format!("{} has no release {tag}", remote::REPO))?;
        let mut deleted = Vec::new();
        for name in &names {
            if assets.iter().any(|a| &a.name == name) {
                remote::delete_asset(remote::REPO, &tag, name)?;
                deleted.push(name.clone());
            } else {
                eprintln!("[info] {name} is not an asset of {tag} (withdrawn before)");
            }
        }
        Ok(deleted)
    })());
    step("release notes", prepend(&tag, &line));
    if deleted.is_empty() {
        println!("{tag}: nothing left to delete; its notes point at {newest_tag}");
    } else {
        println!("{tag}: deleted {}; its notes point at {newest_tag}; every other asset stays", deleted.join(", "));
    }
    Ok(())
}

/// A committed key signed `bytes`.
fn by_us(root: &Path, bytes: &[u8], sig: &str, what: &str) -> Result<()> {
    ensure!(keys::signer(&keys::committed(root)?, bytes, sig).is_some(), "no key of {} signed {what}", keys::KEYS_DIR);
    Ok(())
}

fn names_of(kinds: &[&str]) -> String {
    kinds
        .iter()
        .map(|k| if *k == "iso" { "ISO" } else { "boot.tar.zst" })
        .collect::<Vec<_>>()
        .join(" and ")
}

/// Put `line` at the top of the release body, removing every earlier withdrawn or kept line.
fn prepend(tag: &str, line: &str) -> Result<()> {
    let body = remote::release_body(remote::REPO, tag)?;
    // Either path clears both lines it may have written before.
    let rest: Vec<&str> = body.lines().filter(|l| !l.starts_with(WITHDRAWN) && !l.starts_with(KEPT)).collect();
    let rest = rest.join("\n");
    let new = format!("{line}\n\n{}\n", rest.trim());
    if body.trim() == new.trim() {
        eprintln!("[info] the notes of {tag} already say this");
        return Ok(());
    }
    remote::set_release_body(remote::REPO, tag, &new)
}
