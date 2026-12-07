//! `release publish`: the nine steps of docs/release-keys.md ("Publishing a release").

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::keys::{self, PubKey};
use super::remote;
use super::signer::{self, Signing};
use super::sources;
use super::{Ctx, SIGNING_FLAGS, SIGNING_VALUED, flag, option, options_all, step};

/// The channel the OS's systems see now.
pub struct Current {
    pub bytes: Vec<u8>,
    pub sig: String,
    pub manifest: Value,
}

impl Current {
    pub fn serial(&self) -> u64 {
        self.manifest["serial"].as_u64().unwrap_or(0)
    }
}

pub fn channel_path(os: &str) -> String {
    format!("channels/{os}/stable.json")
}

/// The OS's current `stable.json` and `.sig` from the releases repository, if it has one.
pub fn current_channel(os: &str) -> Result<Option<Current>> {
    let path = channel_path(os);
    let Some(bytes) = remote::repo_file(&path)? else {
        return Ok(None);
    };
    let sig = remote::repo_file(&format!("{path}.sig"))?
        .with_context(|| format!("{} has {path} but no {path}.sig", remote::REPO))?;
    let manifest: Value = serde_json::from_slice(&bytes).with_context(|| format!("{path} is not JSON"))?;
    Ok(Some(Current {
        bytes,
        sig: String::from_utf8(sig).with_context(|| format!("{path}.sig is not text"))?,
        manifest,
    }))
}

/// The published list of withdrawn keys (`channels/revoked.json`), its signature checked
/// against the committed root keys. Empty when there is none.
pub fn current_revoked(root: &Path) -> Result<Vec<PubKey>> {
    let Some(bytes) = remote::repo_file("channels/revoked.json")? else {
        return Ok(Vec::new());
    };
    let sig = remote::repo_file("channels/revoked.json.sig")?
        .context("channels/revoked.json has no .sig in the releases repository")?;
    let committed = keys::committed(root)?;
    let roots: Vec<PubKey> = committed.into_iter().filter(PubKey::root).collect();
    ensure!(
        keys::signer(&roots, &bytes, &String::from_utf8_lossy(&sig)).is_some(),
        "channels/revoked.json in the releases repository is not signed by a committed root key; check the \
         repository (docs/release-keys.md, \"Release key stolen or suspected\")"
    );
    let list: Value = serde_json::from_slice(&bytes).context("channels/revoked.json is not JSON")?;
    keys::revoked_entries(&list)
}

/// The keys systems on the current channel's release trust: the key that verifies the current
/// channel (from the committed keys and the current manifest's `keys`) and every key of that
/// manifest's `keys`.
pub fn current_trust(root: &Path, current: &Current) -> Result<Vec<PubKey>> {
    let own = keys::from_manifest(&current.manifest)?;
    let candidates = keys::union(&keys::committed(root)?, &own);
    let signer = keys::signer(&candidates, &current.bytes, &current.sig).with_context(|| {
        "the current channel's signature matches none of the committed keys or its own `keys`; look at it with \
         `cargo xtask release status` before publishing over it"
    })?;
    Ok(keys::union(std::slice::from_ref(signer), &own))
}

/// Check that `bytes` + `sig` verify with a key of `own` (what the release's base trusts) and,
/// when there is a current channel, with a key of `trusted_now`, and that no verifying key is
/// withdrawn.
pub fn check_signature(
    what: &str,
    bytes: &[u8],
    sig: &str,
    own: &[PubKey],
    trusted_now: Option<&[PubKey]>,
    revoked: &[PubKey],
) -> Result<()> {
    let names = |keys: &[PubKey]| keys.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ");
    let by_own = keys::signers(own, bytes, sig);
    ensure!(
        !by_own.is_empty(),
        "{what}'s signature verifies with none of the keys this release's base trusts ({}); the wrong --key?",
        names(own)
    );
    let mut used: Vec<&PubKey> = by_own.clone();
    if let Some(now) = trusted_now {
        let by_now = keys::signers(now, bytes, sig);
        ensure!(
            !by_now.is_empty(),
            "{what}'s signature verifies with none of the keys systems on the current release trust ({}); \
             they would refuse it",
            names(now)
        );
        used.extend(by_now);
    }
    for key in used {
        ensure!(
            !revoked.iter().any(|r| r.raw == key.raw),
            "{what} is signed by {}, which channels/revoked.json withdraws",
            key.name
        );
    }
    Ok(())
}

pub fn run(args: &[String]) -> Result<()> {
    let mut valued =
        vec!["--dir", "--prepare", "--signatures", "--break-trust-of", "--promote-without-sources", "--allow-unverified"];
    valued.extend(SIGNING_VALUED);
    let mut flags = vec![
        "--dry-run",
        "--allow-dirty",
        "--allow-unpushed",
        "--allow-serial-gap",
        "--skip-mirror-check",
        distro_builder::release_media::ALLOW_FLAG,
    ];
    flags.extend(SIGNING_FLAGS);
    let (positional, options) = super::parse(args, &valued, &flags)?;
    ensure!(positional.len() == 1, "{}", super::USAGE);
    let distro = positional[0].clone();
    let prepare = option(&options, "--prepare").map(PathBuf::from);
    let signatures = option(&options, "--signatures").map(PathBuf::from);
    let dry_run = flag(&options, "--dry-run");
    ensure!(
        !(prepare.is_some() && signatures.is_some()),
        "--prepare and --signatures are two separate runs: prepare, sign offline, then --signatures"
    );
    ensure!(!(dry_run && prepare.is_some()), "--prepare sends nothing anyway; drop --dry-run");
    let root = crate::util::repo::repo_root()?;

    // The gate (docs/production-readiness-designs/21-testing-and-ci.md, part 4): only a folder a
    // clean release-level gate report built and passed, with its hardware records.
    let (gate_dir, verification) = step(
        "gate",
        crate::tasks::gate::publish_check(
            &root,
            &distro,
            option(&options, "--dir").map(Path::new),
            option(&options, "--allow-unverified"),
        ),
    );
    let (ctx, mut manifest, mut files) = step(
        "manifest",
        (|| {
            let dir = match gate_dir {
                Some(d) => d,
                None => super::newest_release_dir(&root, &distro)?,
            };
            let (ctx, mut manifest, files) = super::fill_manifest(&dir)?;
            let base = ctx.dir.join("base.tar.zst");
            eprintln!("[info] reading the trusted keys from {}", base.display());
            let base_keys = keys::from_base(&base)?;
            ensure!(
                !base_keys.is_empty(),
                "{} holds no public key in {}; systems on it would refuse every release",
                base.display(),
                keys::BASE_KEYS_DIR
            );
            manifest["keys"] = Value::Array(base_keys.iter().map(PubKey::to_json).collect());
            manifest["verification"] = verification;
            Ok((ctx, manifest, files))
        })(),
    );
    step(
        "test hooks",
        (|| {
            // Release media carry no test hooks (the combiner checked at build time; this
            // checks the files that are about to go up). The override is recorded in the
            // signed manifest, which 1.0 recupdate ignores (unknown fields).
            let variant = distro_contract::load(&root, &distro)?;
            let found = distro_builder::release_media::findings(&variant, &ctx.dir)?;
            if !found.is_empty() {
                ensure!(
                    flag(&options, distro_builder::release_media::ALLOW_FLAG),
                    "{}",
                    distro_builder::release_media::refusal(&variant, &found)
                );
                eprintln!(
                    "[warn] publishing release media with test hooks because of {}; the release notes must say so:\n  - {}",
                    distro_builder::release_media::ALLOW_FLAG,
                    found.join("\n  - ")
                );
                manifest["test_hooks"] = Value::Bool(true);
            }
            Ok(())
        })(),
    );
    // The source gate (D6): reads only, here and on --dry-run and --prepare; the upload runs
    // after the token. --promote-without-sources goes into the signed manifest as `source_gap`
    // (every reader of release.json and stable.json ignores fields it does not know).
    let source_gap = option(&options, "--promote-without-sources").map(str::to_owned);
    let source_gate = step(
        "sources",
        (|| {
            if let Some(reason) = &source_gap {
                ensure!(!reason.trim().is_empty(), "--promote-without-sources needs a reason; it is published");
                manifest["source_gap"] = Value::String(reason.clone());
            }
            let serial = manifest["serial"].as_u64().unwrap_or(0);
            sources::Gate::check(&ctx.dir, &distro, &ctx.os, serial, source_gap.as_deref())
        })(),
    );
    step(
        "provenance",
        provenance(&root, &manifest, flag(&options, "--allow-dirty"), flag(&options, "--allow-unpushed")),
    );
    step("mirror", crate::tasks::mirror::publish_gate(&root, flag(&options, "--skip-mirror-check")));
    let serial = manifest["serial"].as_u64().unwrap_or(0);
    let current = step(
        "serial",
        (|| {
            let current = current_channel(&ctx.os)?;
            match &current {
                None => eprintln!("[info] {} has no channel for {} yet; this is its first release", remote::REPO, ctx.os),
                Some(c) => {
                    let old = c.serial();
                    ensure!(
                        serial > old,
                        "the channel already points at serial {old} and this release is serial {serial}; a new release \
                         needs serial {} (release_serial in the variant's distro.toml), and re-signing the release the \
                         channel shows is `cargo xtask release refresh {}`",
                        old + 1,
                        ctx.os
                    );
                    ensure!(
                        serial == old + 1 || flag(&options, "--allow-serial-gap"),
                        "this release is serial {serial} and the channel is at {old}; serials go up by one. Pass \
                         --allow-serial-gap to skip {} on purpose",
                        if serial == old + 2 { format!("{}", old + 1) } else { format!("{} to {}", old + 1, serial - 1) }
                    );
                }
            }
            Ok(current)
        })(),
    );

    let release_bytes = super::manifest_bytes(&manifest)?;
    let release = ctx.dir.join("release.json");
    let stable = ctx.dir.join("stable.json");

    if let Some(dir) = &prepare {
        let channel = super::new_channel_object();
        let stable_bytes = super::manifest_bytes(&super::channel_copy(&manifest, &channel)?)?;
        super::write_file(dir, "release.json", &release_bytes)?;
        super::write_file(dir, "stable.json", &stable_bytes)?;
        super::write_sums(dir, &["release.json", "stable.json"])?;
        println!(
            "prepared {} in {}. On the offline machine run\n  levitate-release-key sign KEY.age {}/release.json {}/stable.json\n\
             compare the SHA-256 it prints with {}/SHA256SUMS, bring the folder back and run\n  \
             cargo xtask release publish {distro} --dir {} --signatures {}\nwithin {} days.",
            ctx.tag,
            dir.display(),
            dir.display(),
            dir.display(),
            dir.display(),
            ctx.dir.display(),
            dir.display(),
            super::PREPARED_MAX_AGE_DAYS
        );
        return Ok(());
    }

    let signing = if let Some(dir) = &signatures {
        step("signatures", take_signatures(dir, &manifest, &release_bytes, &release, &stable));
        None
    } else {
        let signing = step("signer", Signing::from_options(&options));
        step(
            "sign",
            (|| {
                let channel = super::new_channel_object();
                let stable_bytes = super::manifest_bytes(&super::channel_copy(&manifest, &channel)?)?;
                fs::write(&release, &release_bytes)?;
                fs::write(&stable, &stable_bytes)?;
                let public = signing.sign(&[release.clone(), stable.clone()])?;
                eprintln!("[info] the signer used the key {public} ({})", signing.key().display());
                Ok(())
            })(),
        );
        Some(signing)
    };
    let stable_bytes = fs::read(&stable)?;
    let stable_sig = fs::read_to_string(super::sig_path(&stable))?;
    let release_sig = fs::read_to_string(super::sig_path(&release))?;

    step(
        "verify",
        (|| {
            let own = keys::from_manifest(&manifest)?;
            let trusted_now = match &current {
                Some(c) => Some(current_trust(&root, c)?),
                None => None,
            };
            let revoked = current_revoked(&root)?;
            check_signature("release.json", &release_bytes, &release_sig, &own, trusted_now.as_deref(), &revoked)?;
            check_signature("stable.json", &stable_bytes, &stable_sig, &own, trusted_now.as_deref(), &revoked)?;
            keys::require_one_line_before_cutoff(&root, &stable_sig, "stable.json.sig")?;
            Ok(())
        })(),
    );
    step(
        "trust path",
        (|| {
            let break_trust_of = options_all(&options, "--break-trust-of")
                .into_iter()
                .map(|v| v.parse::<u64>().with_context(|| format!("--break-trust-of {v}: give a published serial number")))
                .collect::<Result<Vec<_>>>()?;
            let report = crate::tasks::trust_path::check(&root, &ctx.os, &ctx.dir, &break_trust_of, true)?;
            eprintln!("{report}");
            Ok(())
        })(),
    );
    files.push(release.clone());
    files.push(super::sig_path(&release));

    if dry_run {
        println!("dry run: nothing left this machine. Steps 6 to 9 would:");
        println!("  upload into the release {} of {}:", ctx.tag, remote::REPO);
        for file in &files {
            println!("    {} ({} bytes)", file.display(), fs::metadata(file)?.len());
        }
        println!("  check every asset's SHA-256 digest against the manifest");
        for line in source_gate.dry_run_lines() {
            println!("{line}");
        }
        if let Some(reason) = &source_gap {
            println!("  add to the notes of {}: {}", ctx.tag, sources::Gate::body_line(reason));
        }
        println!("  push {} and its .sig ({})", channel_path(&ctx.os), stable.display());
        println!("  read back {}", remote::raw_url(&channel_path(&ctx.os)));
        return Ok(());
    }

    step("token", signer::use_publish_token(&options, signing.as_ref()));
    step("sources upload", source_gate.upload());
    step("upload", upload(&ctx, &files, current.as_ref().map(Current::serial)));
    step("check assets", check_assets(&ctx, &files));
    if let Some(reason) = &source_gap {
        step("release notes", (|| {
            let line = sources::Gate::body_line(reason);
            let body = remote::release_body(remote::REPO, &ctx.tag)?;
            if body.contains(&line) {
                return Ok(());
            }
            remote::set_release_body(remote::REPO, &ctx.tag, &format!("{}\n\n{line}\n", body.trim_end()))
        })());
    }
    step("sources check", source_gate.recheck());
    step("channel", push_channel(&ctx.os, &stable, &format!(
        "Channel stable: {} {} (serial {serial})",
        ctx.os,
        manifest["version"].as_str().unwrap_or("")
    ), serial));
    step("read back", read_back(&root, &ctx.os, &stable_bytes));
    let commit = manifest["source"]["commit"].as_str().unwrap_or_default();
    step("tag", crate::tasks::mirror::tag_release(&root, &ctx.os, serial, commit));
    println!(
        "published {} {} (serial {serial}) to {}",
        ctx.os,
        manifest["version"].as_str().unwrap_or(""),
        remote::REPO
    );
    Ok(())
}

/// `--signatures DIR`: the bytes in DIR are unchanged since `--prepare`, a fresh run gives
/// the same `release.json`, `issued` is at most 7 days old; the files go into the release
/// folder for the next steps.
fn take_signatures(dir: &Path, manifest: &Value, release_bytes: &[u8], release: &Path, stable: &Path) -> Result<()> {
    super::check_sums(dir)?;
    let prepared = fs::read(dir.join("release.json"))?;
    ensure!(
        prepared == release_bytes,
        "{}/release.json differs from what a fresh run of the steps up to serial gives; the release folder changed since \
         --prepare, so prepare and sign again",
        dir.display()
    );
    let stable_bytes = fs::read(dir.join("stable.json"))?;
    let prepared_stable: Value = serde_json::from_slice(&stable_bytes).context("stable.json is not JSON")?;
    let channel = prepared_stable["channel"].clone();
    let issued = channel["issued"].as_str().and_then(super::time::parse).context("stable.json has no channel.issued")?;
    ensure!(
        super::time::now() - issued <= super::PREPARED_MAX_AGE_DAYS * super::time::DAY,
        "the prepared channel was issued on {}, more than {} days ago; prepare and sign again",
        channel["issued"].as_str().unwrap_or(""),
        super::PREPARED_MAX_AGE_DAYS
    );
    let fresh = super::manifest_bytes(&super::channel_copy(manifest, &channel)?)?;
    ensure!(
        fresh == stable_bytes,
        "{}/stable.json is not this release's manifest plus its channel object; prepare and sign again",
        dir.display()
    );
    for name in ["release.json", "stable.json"] {
        let sig = dir.join(format!("{name}.sig"));
        ensure!(sig.is_file(), "{} is missing; sign the folder on the offline machine first", sig.display());
    }
    fs::write(release, release_bytes)?;
    fs::copy(dir.join("release.json.sig"), super::sig_path(release))?;
    fs::write(stable, &stable_bytes)?;
    fs::copy(dir.join("stable.json.sig"), super::sig_path(stable))?;
    Ok(())
}

/// Step 2: the manifest's `source` names committed, pushed source.
fn provenance(root: &Path, manifest: &Value, allow_dirty: bool, allow_unpushed: bool) -> Result<()> {
    let source = &manifest["source"];
    ensure!(
        source.is_object(),
        "release.json has no `source` block: it was built before the build recorded its source; build the release again"
    );
    if source["dirty"].as_bool() != Some(false) {
        ensure!(
            allow_dirty,
            "the release was built from a changed tree (source.dirty is true); build it again from a clean worktree, \
             or pass --allow-dirty (the signed manifest keeps \"dirty\": true)"
        );
        eprintln!("[warn] publishing a release built from a changed tree because of --allow-dirty");
    }
    let commit = source["commit"].as_str().filter(|c| !c.is_empty()).context("source.commit is empty")?;
    let mut missing = Vec::new();
    let slug = github_slug(&git_url(root, None)?)?;
    let status = remote::exec("gh", &["api", &format!("repos/{slug}/compare/{commit}...master"), "--jq", ".status"], None, 60);
    match status.as_deref().map(str::trim) {
        Ok("ahead" | "identical") => {}
        Ok(other) => missing.push(format!("the superproject commit {commit} is not on master of {slug} ({other})")),
        Err(error) => missing.push(format!("the superproject commit {commit} is not on {slug}: {}", first_line(error))),
    }
    for (path, sha) in source["submodules"].as_object().into_iter().flatten() {
        let sha = sha.as_str().unwrap_or("");
        let slug = match git_url(root, Some(path)).and_then(|url| github_slug(&url)) {
            Ok(slug) => slug,
            Err(error) => {
                missing.push(format!("{path}: {error:#}"));
                continue;
            }
        };
        if let Err(error) = remote::exec("gh", &["api", &format!("repos/{slug}/commits/{sha}"), "--jq", ".sha"], None, 60) {
            missing.push(format!("{path} {sha} is not on {slug}: {}", first_line(&error)));
        }
    }
    if !missing.is_empty() {
        ensure!(
            allow_unpushed,
            "push it first; the published release must point at source anyone can fetch ({}). Pass --allow-unpushed \
             to publish anyway",
            missing.join("; ")
        );
        eprintln!("[warn] publishing with unpushed source because of --allow-unpushed: {}", missing.join("; "));
    }
    Ok(())
}

fn first_line(error: &anyhow::Error) -> String {
    format!("{error:#}").lines().next().unwrap_or("").to_owned()
}

/// The fetch URL of the superproject (`None`) or of a submodule at `path`.
fn git_url(root: &Path, path: Option<&str>) -> Result<String> {
    let run = |dir: &Path, args: &[&str]| -> Option<String> {
        let output = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
        output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    match path {
        None => run(root, &["remote", "get-url", "origin"]).context("the superproject has no origin remote"),
        Some(path) => {
            let dir = root.join(path);
            if dir.join(".git").exists()
                && let Some(url) = run(&dir, &["remote", "get-url", "origin"])
            {
                return Ok(url);
            }
            let names = run(root, &["config", "-f", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"]).unwrap_or_default();
            let name = names
                .lines()
                .find_map(|l| l.split_once(' ').filter(|(_, p)| *p == path).map(|(k, _)| k.to_owned()))
                .with_context(|| format!("{path} is in no .gitmodules entry and has no checkout"))?;
            let key = name.trim_end_matches(".path").to_owned() + ".url";
            run(root, &["config", "-f", ".gitmodules", &key]).with_context(|| format!("no url for {path} in .gitmodules"))
        }
    }
}

/// `owner/repo` of a GitHub URL (https or ssh).
fn github_slug(url: &str) -> Result<String> {
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("git@github.com:"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))
        .with_context(|| format!("{url} is not a GitHub repository; check that its commit is pushed by hand and pass --allow-unpushed"))?;
    Ok(rest.trim_end_matches('/').trim_end_matches(".git").to_owned())
}

/// Step 6: upload what GitHub does not hold byte for byte (by its SHA-256 digest). A release
/// the channel already shows is frozen.
fn upload(ctx: &Ctx, files: &[PathBuf], channel_serial: Option<u64>) -> Result<()> {
    let serial: u64 = ctx.tag.rsplit('-').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    ensure!(
        channel_serial != Some(serial),
        "the channel already points at {}; its assets are frozen once systems can see them (only `cargo xtask \
         release resign` adds a signature to it)",
        ctx.tag
    );
    let assets = match remote::assets(&ctx.tag)? {
        Some(assets) => assets,
        None => {
            remote::create_release(&ctx.tag)?;
            Vec::new()
        }
    };
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let size = fs::metadata(file)?.len();
        let sha = super::sha256_file(file)?;
        if let Some(asset) = assets.iter().find(|a| a.name == name) {
            match asset.sha256() {
                Some(digest) if digest == sha => {
                    eprintln!("[info] {name} is already uploaded (SHA-256 {sha})");
                    continue;
                }
                Some(_) => eprintln!("[info] {name} differs from the uploaded asset; replacing it"),
                None => eprintln!("[info] GitHub reports no digest for {name}; uploading it again"),
            }
        }
        eprintln!("[info] uploading {name} ({size} bytes)");
        remote::upload(&ctx.tag, file)?;
    }
    Ok(())
}

/// Step 7: every asset's digest matches the local file.
fn check_assets(ctx: &Ctx, files: &[PathBuf]) -> Result<()> {
    let assets = remote::assets(&ctx.tag)?.with_context(|| format!("the release {} is gone", ctx.tag))?;
    for file in files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let sha = super::sha256_file(file)?;
        let asset = assets.iter().find(|a| a.name == name).with_context(|| format!("{name} is not an asset of {}", ctx.tag))?;
        let size = fs::metadata(file)?.len();
        ensure!(asset.size == size, "the asset {name} has {} bytes, the local file {size}; run publish again", asset.size);
        let digest = asset
            .sha256()
            .with_context(|| format!("GitHub reports no SHA-256 digest for {name}; run publish again to upload it once more"))?;
        ensure!(digest == sha, "the asset {name} has SHA-256 {digest}, the local file {sha}; run publish again");
    }
    Ok(())
}

/// Step 8 (and `refresh`): commit and push `channels/<os>/stable.json` and its `.sig`.
pub fn push_channel(os: &str, stable: &Path, message: &str, serial: u64) -> Result<()> {
    let clone = remote::clone()?;
    let folder = clone.dir.join("channels").join(os);
    let target = folder.join("stable.json");
    if let Ok(text) = fs::read_to_string(&target)
        && let Ok(old) = serde_json::from_str::<Value>(&text)
        && let Some(old) = old["serial"].as_u64()
    {
        ensure!(old <= serial, "the channel moved to serial {old} meanwhile, higher than {serial}; serials only go up");
    }
    fs::create_dir_all(&folder)?;
    fs::copy(stable, &target)?;
    fs::copy(super::sig_path(stable), folder.join("stable.json.sig"))?;
    if !clone.commit_and_push(&["channels"], message)? {
        eprintln!("[info] the channel already holds these bytes");
    }
    Ok(())
}

/// Step 9 (and `refresh`): the raw URL serves the pushed bytes and they verify with the
/// committed keys and the manifest's own `keys`, as recupdate checks them. GitHub's cache may
/// take minutes: retried for up to 5 minutes.
pub fn read_back(root: &Path, os: &str, expected: &[u8]) -> Result<()> {
    let path = channel_path(os);
    let url = remote::raw_url(&path);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        let bytes = remote::fetch_url(&url)?;
        let sig = remote::fetch_url(&format!("{url}.sig"))?;
        if let (Some(bytes), Some(sig)) = (bytes, sig)
            && bytes == expected
        {
            let manifest: Value = serde_json::from_slice(&bytes).with_context(|| format!("{url} is not JSON"))?;
            let candidates = keys::union(&keys::committed(root)?, &keys::from_manifest(&manifest)?);
            let signer = keys::signer(&candidates, &bytes, &String::from_utf8_lossy(&sig))
                .with_context(|| format!("{url}.sig verifies with no committed key"))?;
            ensure!(manifest["os"] == json!(os), "{url} is for {}, not {os}", manifest["os"]);
            eprintln!("[info] {url} serves the new channel, signed by {}", signer.name);
            return Ok(());
        }
        if std::time::Instant::now() > deadline {
            bail!(
                "{url} does not serve the new channel after 5 minutes; the release is published, but the channel may \
                 not be visible yet. Check it later with `cargo xtask release status {os}`"
            );
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
}
