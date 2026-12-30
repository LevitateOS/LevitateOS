//! `release publish`: the nine steps of docs/release-keys.md ("Publishing a release").

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::keys::{self, PubKey};
use super::programs;
use super::remote;
use super::signer::{self, Signing};
use super::sources;
use super::{Ctx, SIGNING_FLAGS, SIGNING_VALUED, flag, option, options_all, step};

/// `--notes-only`: replace the body of an existing release and nothing else.
const NOTES_ONLY: &str = "--notes-only";
/// Go on with a release that is already public on GitHub while the channel does not show it.
const RESUME: &str = "--resume";
/// The override that records why security reporting is not ready.
const NO_SECURITY_CHECK: &str = "--no-security-contact-check";
/// Publish a release whose app is older than the signed update of it that systems have now.
const ALLOW_OLDER_APPS: &str = "--allow-older-apps";
/// `SECURITY.md` sends reporters here for both OSes.
const SECURITY_REPO: &str = "LevitateOS/LevitateOS";
/// The site's RFC 9116 file, which the release body's reporters rely on.
const SECURITY_TXT: &str = "docs/website/public/.well-known/security.txt";
/// The security gate refuses a `security.txt` that expires sooner than this.
const SECURITY_TXT_MIN_DAYS: i64 = 30;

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
    let mut valued = vec![
        "--dir",
        "--prepare",
        "--signatures",
        "--break-trust-of",
        "--promote-without-sources",
        "--allow-missing-hardware",
        "--notes-file",
        "--serial",
        NO_SECURITY_CHECK,
    ];
    valued.extend(SIGNING_VALUED);
    let mut flags = vec![
        "--dry-run",
        "--allow-dirty",
        "--allow-unpushed",
        "--allow-serial-gap",
        "--skip-mirror-check",
        ALLOW_OLDER_APPS,
        NOTES_ONLY,
        RESUME,
        distro_builder::release_media::ALLOW_FLAG,
    ];
    flags.extend(SIGNING_FLAGS);
    let (positional, options) = super::parse(args, &valued, &flags)?;
    ensure!(positional.len() == 1, "{}", super::USAGE);
    let distro = positional[0].clone();
    let root = crate::util::repo::repo_root()?;
    if flag(&options, NOTES_ONLY) {
        return notes_only(&root, &distro, &options);
    }
    let variant = distro_contract::load(&root, &distro)?;
    let identity = &variant.contract.identity;
    step(
        "version",
        super::version::check(
            &identity.os_id,
            &identity.os_name,
            identity.release_serial,
            &identity.os_version,
        ),
    );
    let prepare = option(&options, "--prepare").map(PathBuf::from);
    let signatures = option(&options, "--signatures").map(PathBuf::from);
    let dry_run = flag(&options, "--dry-run");
    ensure!(
        !(prepare.is_some() && signatures.is_some()),
        "--prepare and --signatures are two separate runs: prepare, sign offline, then --signatures"
    );
    ensure!(!(dry_run && prepare.is_some()), "--prepare sends nothing anyway; drop --dry-run");
    ensure!(
        option(&options, "--serial").is_none(),
        "--serial names the release --notes-only edits; without it publish takes the release folder's own serial"
    );

    // The gate (docs/production-readiness-designs/21-testing-and-ci.md, part 4): only a folder a
    // clean release-level gate report built and passed, with its hardware records.
    let (gate_dir, verification, gated) = step(
        "gate",
        crate::tasks::gate::publish_check(
            &root,
            &distro,
            option(&options, "--dir").map(Path::new),
            option(&options, "--allow-missing-hardware"),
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
            check_gated_files(&ctx.dir, &files, &gated)?;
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
    let built = (
        ctx.os.as_str(),
        manifest["serial"].as_u64().unwrap_or(0),
        manifest["version"].as_str().unwrap_or_default(),
    );
    if built != (identity.os_id.as_str(), identity.release_serial, identity.os_version.as_str()) {
        step(
            "version of the release",
            super::version::check(built.0, &identity.os_name, built.1, built.2),
        );
    }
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
        provenance(&root, &mut manifest, flag(&options, "--allow-dirty"), flag(&options, "--allow-unpushed")),
    );
    step(
        "tag free",
        check_tag(
            &root,
            &format!("{}-{}", ctx.os, manifest["serial"].as_u64().unwrap_or(0)),
            manifest["source"]["commit"].as_str().unwrap_or_default(),
        ),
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

    // The release comes with the next list of program updates, the first one empty. What systems
    // were offered stays in it, so the release must not have an older one of those programs.
    let recipes = tempfile::tempdir()?;
    let old_list = step("list of program updates", programs::current(&root, &ctx.os));
    let archives = step(
        "programs",
        (|| {
            super::own_update::unpack_recipes(&ctx.dir.join("recipes.tar.zst"), recipes.path())?;
            let channel = current.as_ref().map_or(&Value::Null, |c| &c.manifest);
            super::app_update::publish_gate(&root, &distro, channel, old_list.as_ref(), recipes.path(), flag(&options, ALLOW_OLDER_APPS))?;
            programs::release_archives(recipes.path(), &ctx.dir.join(distro_builder::own_programs::ARCHIVES))
        })(),
    );

    let security_override = step("security", security_gate(&root, &options));
    let release_body = step("notes", body(&root, &distro, &options, &ctx, &manifest, security_override.as_deref()));

    let release_bytes = super::manifest_bytes(&manifest)?;
    let release = ctx.dir.join("release.json");
    let stable = ctx.dir.join("stable.json");
    let list = ctx.dir.join(programs::FILE);
    // A commit of the releases repository for a first list, which names no recipe yet.
    let next_list = |commit: &str| programs::next(&root, &ctx.os, old_list.as_ref(), serial, commit, None);

    if let Some(dir) = &prepare {
        let channel = super::new_channel_object();
        let stable_bytes = super::manifest_bytes(&super::channel_copy(&manifest, &channel)?)?;
        super::write_file(dir, "release.json", &release_bytes)?;
        super::write_file(dir, "stable.json", &stable_bytes)?;
        super::write_file(dir, programs::FILE, &programs::bytes(&next_list(&remote::clone()?.head()?)?)?)?;
        super::write_sums(dir, &["release.json", "stable.json", programs::FILE])?;
        println!(
            "prepared {} in {}. On the offline machine run\n  levitate-release-key sign KEY.age {}/release.json {}/stable.json {}/{}\n\
             compare the SHA-256 it prints with {}/SHA256SUMS, bring the folder back and run\n  \
             cargo xtask release publish {distro} --dir {} --signatures {}\nwithin {} days.",
            ctx.tag,
            dir.display(),
            dir.display(),
            dir.display(),
            dir.display(),
            programs::FILE,
            dir.display(),
            ctx.dir.display(),
            dir.display(),
            super::PREPARED_MAX_AGE_DAYS
        );
        return Ok(());
    }

    let signing = if let Some(dir) = &signatures {
        step(
            "signatures",
            (|| {
                take_signatures(dir, &manifest, &release_bytes, &release, &stable)?;
                let prepared = dir.join(programs::FILE);
                let value: Value = serde_json::from_slice(&fs::read(&prepared)?)?;
                let bytes = programs::prepared(&prepared, next_list(value["commit"].as_str().unwrap_or_default())?)?;
                fs::write(&list, bytes)?;
                fs::copy(super::sig_path(&prepared), super::sig_path(&list))?;
                Ok(())
            })(),
        );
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
                fs::write(&list, programs::bytes(&next_list(&remote::clone()?.head()?)?)?)?;
                let public = signing.sign(&[release.clone(), stable.clone(), list.clone()])?;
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
            let list_sig = fs::read_to_string(super::sig_path(&list))?;
            check_signature(programs::FILE, &fs::read(&list)?, &list_sig, &own, trusted_now.as_deref(), &revoked)?;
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
        println!("  upload into the draft release {} of {}:", ctx.tag, remote::REPO);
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
        println!("  set the body of {} to:\n---\n{release_body}---", ctx.tag);
        println!("  make the release {} public", ctx.tag);
        for (url, _) in &archives {
            println!("  upload {url} unless it is there");
        }
        println!("  push {} and its .sig ({}), and in the same push", channel_path(&ctx.os), stable.display());
        println!("  {} and its .sig ({})", programs::path(&ctx.os), list.display());
        println!("  read back {}", remote::raw_url(&channel_path(&ctx.os)));
        return Ok(());
    }

    // The archives of our own programs, whose addresses the release's recipes name. Both writes are
    // of the everyday gh login.
    step(
        "program archives",
        archives.iter().try_for_each(|(url, sha256)| {
            programs::upload_archive(url, sha256, &ctx.dir.join(distro_builder::own_programs::ARCHIVES))?;
            crate::tasks::mirror::hold(&root, url, sha256)
        }),
    );
    step("token", signer::use_publish_token(&options, signing.as_ref()));
    step("sources upload", source_gate.upload());
    step("upload", upload(&ctx, &files, current.as_ref().map(Current::serial), &release_body, flag(&options, RESUME)));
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
    if manifest.get("container").is_some() {
        step("container registry", push_container(&ctx, &manifest));
    }
    step("sources check", source_gate.recheck());
    step("publish release", remote::publish_release(&ctx.tag));
    step("channel", push_channel(&ctx.os, &stable, Some(&list), &format!(
        "Channel stable: {} {} (serial {serial})",
        ctx.os,
        manifest["version"].as_str().unwrap_or("")
    ), serial));
    step("read back", read_back(&root, &ctx.os, &stable_bytes));
    step("read back the programs", programs::read_back(&root, &ctx.os, &fs::read(&list)?));
    let commit = manifest["source"]["commit"].as_str().unwrap_or_default();
    step("tag", crate::tasks::mirror::tag_release(&root, &ctx.os, serial, commit));
    println!(
        "published {} {} (serial {serial}) to {}",
        ctx.os,
        manifest["version"].as_str().unwrap_or(""),
        remote::REPO
    );
    not_in_release(&root, commit);
    Ok(())
}

/// What the superproject's default branch on the remote holds beyond the released commit, so
/// the owner sees what is not in this release.
fn not_in_release(root: &Path, commit: &str) {
    let ask = || -> Result<(String, String)> {
        let slug = github_slug(&git_url(root, None)?)?;
        let branch = remote::default_branch(&slug)?;
        let endpoint = format!("repos/{slug}/compare/{commit}...{branch}");
        let jq = r#".ahead_by, (.commits[:20][] | "  " + .sha[:12] + " " + (.commit.message | split("\n")[0]))"#;
        let answer = remote::exec("gh", &["api", &endpoint, "--jq", jq], None, 60)?;
        Ok((branch, answer))
    };
    match ask() {
        Ok((branch, answer)) => {
            let mut lines = answer.trim_end().lines();
            let ahead: u64 = lines.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            if ahead == 0 {
                return;
            }
            let shown = if ahead > 20 { ", the first 20" } else { "" };
            println!("not in this release: {ahead} commit(s) on {branch} after {commit}{shown}:");
            lines.for_each(|line| println!("{line}"));
        }
        Err(e) => eprintln!("[warn] cannot tell what is not in this release: {}", first_line(&e)),
    }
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

/// Step 2: the manifest's `source` names committed, pushed source, and each submodule commit is
/// the one the release commit records. `--allow-unpushed` is
/// recorded in the signed manifest as `source.unpushed`, like the other overrides.
fn provenance(root: &Path, manifest: &mut Value, allow_dirty: bool, allow_unpushed: bool) -> Result<()> {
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
    let branch = remote::default_branch(&slug)?;
    let status = remote::exec("gh", &["api", &format!("repos/{slug}/compare/{commit}...{branch}"), "--jq", ".status"], None, 60);
    match status.as_deref().map(str::trim) {
        Ok("ahead" | "identical") => {}
        Ok(other) => missing.push(format!("the superproject commit {commit} is not on {branch} of {slug} ({other})")),
        Err(error) => missing.push(format!("the superproject commit {commit} is not on {branch} of {slug}: {}", first_line(error))),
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
        match recorded_commit(root, &source["submodules"], commit, path) {
            Some(recorded) if recorded == sha => {}
            recorded => missing.push(format!(
                "{path} is at {sha}, but the release commit records {}",
                recorded.as_deref().unwrap_or("no readable commit for it")
            )),
        }
    }
    if !missing.is_empty() {
        ensure!(
            allow_unpushed,
            "push it first; the published release must point at source anyone can fetch ({}). Pass --allow-unpushed \
             to publish anyway",
            missing.join("; ")
        );
        manifest["source"]["unpushed"] = Value::Array(missing.iter().map(|m| Value::String(m.clone())).collect());
        eprintln!("[warn] publishing with unpushed source because of --allow-unpushed: {}", missing.join("; "));
    }
    Ok(())
}

/// The commit recorded for the submodule at `path`: by the release commit, or, for a submodule
/// inside a submodule, by the commit `submodules` names for the one around it.
fn recorded_commit(root: &Path, submodules: &Value, commit: &str, path: &str) -> Option<String> {
    let parent = submodules
        .as_object()?
        .iter()
        .filter_map(|(dir, sha)| Some((dir, sha.as_str()?, path.strip_prefix(dir.as_str())?.strip_prefix('/')?)))
        .max_by_key(|(dir, ..)| dir.len());
    let (dir, commit, path) = match parent {
        Some((dir, sha, rest)) => (root.join(dir), sha, rest),
        None => (root.to_path_buf(), commit, path),
    };
    let output = Command::new("git").arg("-C").arg(dir).args(["ls-tree", commit, "--", path]).output().ok()?;
    let line = String::from_utf8(output.stdout).ok()?;
    let mut fields = line.split_whitespace();
    (fields.next()? == "160000").then(|| fields.nth(1).map(str::to_owned))?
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

/// Every file publish uploads is, byte for byte, one the gate report recorded for the release
/// product (`recorded`: its `files`). The ISO's published name is a link to the build's own.
fn check_gated_files(dir: &Path, files: &[PathBuf], recorded: &Value) -> Result<()> {
    ensure!(
        recorded.is_object(),
        "the gate report records no files for the release product; run the release-level gate on a clean tree again"
    );
    let iso = super::release_iso(dir)?;
    for file in files {
        let built = if file.extension().is_some_and(|e| e == "iso") { &iso } else { file };
        let name = built.file_name().unwrap().to_string_lossy();
        let expected = recorded[name.as_ref()]
            .as_str()
            .with_context(|| format!("the gate report did not check {name}; run the release-level gate again"))?;
        let found = super::sha256_file(file)?;
        ensure!(
            found == expected,
            "{name} changed after the gate checked it (SHA-256 {found}, the report has {expected}); run the \
             release-level gate again"
        );
    }
    Ok(())
}

/// The release tag `tag`, here or on origin, is free or already names `commit`: found before
/// anything is published, not when the tag is made after the channel.
fn check_tag(root: &Path, tag: &str, commit: &str) -> Result<()> {
    let git = |args: &[&str]| remote::exec("git", args, Some(root), 60);
    let reference = format!("refs/tags/{tag}");
    let peeled = format!("{reference}^{{}}");
    let there = git(&["ls-remote", "origin", &reference, &peeled])?;
    // The peeled line of an annotated tag names the commit; a lightweight tag has one line.
    let there = there
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .max_by_key(|(_, name)| name.ends_with("^{}"))
        .map(|(sha, _)| sha.to_owned());
    let here = git(&["rev-parse", "-q", "--verify", &format!("{reference}^{{commit}}")]).ok().map(|s| s.trim().to_owned());
    for at in [there, here].into_iter().flatten() {
        ensure!(at == commit, "the tag {tag} already names {at}, not this release's commit {commit}");
    }
    Ok(())
}

/// Step 6: upload what GitHub does not hold byte for byte (by its SHA-256 digest) into a draft
/// release. A release the channel already shows is frozen. The release's body is this release's
/// notes.
fn upload(ctx: &Ctx, files: &[PathBuf], channel_serial: Option<u64>, body: &str, resume: bool) -> Result<()> {
    let serial: u64 = ctx.tag.rsplit('-').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    ensure!(
        channel_serial != Some(serial),
        "the channel already points at {}; its assets are frozen once systems can see them (only `cargo xtask \
         release resign` adds a signature to it)",
        ctx.tag
    );
    let assets = match remote::draft(&ctx.tag)? {
        Some(draft) => {
            ensure!(
                draft || resume,
                "the release {} is already public in {} while the channel does not show it; look at it, then pass \
                 {RESUME} to go on with it",
                ctx.tag,
                remote::REPO
            );
            remote::set_release_body(remote::REPO, &ctx.tag, body)?;
            remote::assets(&ctx.tag)?.with_context(|| format!("the release {} is gone", ctx.tag))?
        }
        None => {
            remote::create_draft(&ctx.tag, body)?;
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

/// Step 7: the release holds these files and no other, each with the local file's digest.
fn check_assets(ctx: &Ctx, files: &[PathBuf]) -> Result<()> {
    let assets = remote::assets(&ctx.tag)?.with_context(|| format!("the release {} is gone", ctx.tag))?;
    if let Some(extra) = assets.iter().find(|a| !files.iter().any(|f| f.file_name().unwrap().to_string_lossy() == a.name)) {
        bail!(
            "the release {tag} holds {name}, which this publish does not upload; delete it (gh release delete-asset \
             {tag} {name} -R {repo}) and run publish again",
            tag = ctx.tag,
            name = extra.name,
            repo = remote::REPO
        );
    }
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

/// Push the release's AcornOCI image to GHCR under the version, `stable` and `latest` tags,
/// all to the digest the signed manifest names.
fn push_container(ctx: &Ctx, manifest: &Value) -> Result<()> {
    use base64::Engine;
    let container = &manifest["container"];
    let digest = container["digest"]
        .as_str()
        .filter(|d| d.starts_with("sha256:") && d.len() == 71)
        .context("release.json: container.digest is missing or not a sha256 digest")?;
    let version = manifest["version"].as_str().context("release.json has no version")?;
    let archive = ctx.dir.join(super::CONTAINER_TAR);
    ensure!(archive.is_file(), "{} is missing; the release folder has no OCI image to push", archive.display());
    let token = remote::api_token()?;
    let login = remote::github_login()?;
    let scratch = tempfile::tempdir().context("creating a temporary folder for the registry credentials")?;
    let authfile = scratch.path().join("auth.json");
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{login}:{token}"));
    fs::write(
        &authfile,
        serde_json::to_vec(&json!({"auths": {"ghcr.io": {"auth": encoded}}}))?,
    )
    .with_context(|| format!("writing {}", authfile.display()))?;
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&authfile, fs::Permissions::from_mode(0o600))?;
    }
    let tags = [version, "stable", "latest"];
    let destinations: Vec<String> = tags.iter().map(|tag| format!("ghcr.io/levitateos/acornoci:{tag}")).collect();
    eprintln!("[info] pushing {} to {}", archive.display(), destinations.join(", "));
    let pushed = remote::push_oci_archive(&archive, &destinations, Some(&authfile), 1800)
        .context("pushing the AcornOCI image to GHCR")?;
    for (destination, pushed) in destinations.iter().zip(&pushed) {
        ensure!(
            pushed == digest,
            "the image pushed to {destination} has digest {pushed}, the signed manifest names {digest}"
        );
        eprintln!("[info] {destination} is {pushed}");
    }
    Ok(())
}

/// Step 8 (and `refresh`): commit and push `channels/<os>/stable.json` and its `.sig`.
/// With `list`, the signed list of program updates goes along in the same push.
pub fn push_channel(os: &str, stable: &Path, list: Option<&Path>, message: &str, serial: u64) -> Result<()> {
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
    if let Some(list) = list {
        programs::put(&clone, os, list)?;
    }
    if !clone.commit_and_push(&["channels"], message)? {
        eprintln!("[info] the channel already holds these bytes");
    }
    Ok(())
}

/// Step 9 (and `refresh`): the raw URL serves the pushed bytes and they verify with the
/// committed keys and the manifest's own `keys`, as recupdate checks them. GitHub caches the
/// file and its signature apart, for 5 minutes each: retried for up to 6 minutes.
pub fn read_back(root: &Path, os: &str, expected: &[u8]) -> Result<()> {
    let path = channel_path(os);
    let url = remote::raw_url(&path);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(360);
    loop {
        let bytes = remote::fetch_url(&url)?;
        let sig = remote::fetch_url(&format!("{url}.sig"))?;
        if let (Some(bytes), Some(sig)) = (bytes, sig)
            && bytes == expected
        {
            let manifest: Value = serde_json::from_slice(&bytes).with_context(|| format!("{url} is not JSON"))?;
            let candidates = keys::union(&keys::committed(root)?, &keys::from_manifest(&manifest)?);
            ensure!(manifest["os"] == json!(os), "{url} is for {}, not {os}", manifest["os"]);
            if let Some(signer) = keys::signer(&candidates, &bytes, &String::from_utf8_lossy(&sig)) {
                eprintln!("[info] {url} serves the new channel, signed by {}", signer.name);
                return Ok(());
            }
        }
        if std::time::Instant::now() > deadline {
            bail!(
                "{url} does not serve the new channel with its signature after 6 minutes; the release is published, but the channel may \
                 not be visible yet. Check it later with `cargo xtask release status {os}`"
            );
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
}

// ---------------------------------------------------------------- the release body

/// The notes file of a release: `docs/website/src/releases/<os>-<version>.json`.
fn notes_path(root: &Path, os: &str, version: &str) -> PathBuf {
    root.join(super::SITE_NOTES).join(format!("{os}-{version}.json"))
}

/// The version a published release's own `release.json` names, read from the release's assets.
fn published_version(tag: &str) -> Result<String> {
    let scratch = tempfile::tempdir().context("creating a temporary folder for release.json")?;
    remote::download(tag, &["release.json"], scratch.path(), 60)
        .with_context(|| format!("reading {tag}'s release.json from {}", remote::REPO))?;
    let text = fs::read_to_string(scratch.path().join("release.json"))
        .with_context(|| format!("{tag} has no release.json asset in {}", remote::REPO))?;
    let manifest: Value = serde_json::from_str(&text).with_context(|| format!("{tag}'s release.json is not JSON"))?;
    Ok(manifest["version"]
        .as_str()
        .filter(|value| !value.is_empty())
        .with_context(|| format!("{tag}'s release.json has no version"))?
        .to_owned())
}

/// The version a local release folder's own `release.json` names.
fn release_folder_version(dir: &Path) -> Result<String> {
    let path = dir.join("release.json");
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("{} is not JSON", path.display()))?;
    Ok(manifest["version"]
        .as_str()
        .filter(|value| !value.is_empty())
        .with_context(|| format!("{} has no version", path.display()))?
        .to_owned())
}

/// `--notes-only`: replace the body of an existing release from its notes file. No build, no
/// signature, no upload.
fn notes_only(root: &Path, distro: &str, options: &super::Options) -> Result<()> {
    ensure!(
        option(options, "--prepare").is_none() && option(options, "--signatures").is_none(),
        "--notes-only replaces the release body only; drop --prepare and --signatures"
    );
    let variant = distro_contract::load(root, distro)?;
    let os = variant.contract.identity.os_id.clone();
    let serial = match option(options, "--serial") {
        Some(text) => text
            .parse::<u64>()
            .with_context(|| format!("--serial {text}: give the release's serial number"))?,
        None => current_channel(&os)?
            .with_context(|| {
                format!(
                    "{os} has no channel in {}, so there is no release whose body to edit; pass --serial N",
                    remote::REPO
                )
            })?
            .serial(),
    };
    let tag = format!("{os}-{serial}");
    ensure!(
        remote::assets(&tag)?.is_some(),
        "the release {tag} does not exist in {}; check --serial",
        remote::REPO
    );
    // The tag names the release, and its own release.json names the version its systems get. The
    // variant's os_version is the next release being prepared and differs during a cycle, so take
    // the version from the tag: never render one release's notes (or take its ISO hash) for another.
    let tag_version = published_version(&tag)?;
    let path =
        option(options, "--notes-file").map(PathBuf::from).unwrap_or_else(|| notes_path(root, &os, &tag_version));
    let (notes_os, version, notes) = load_notes(&path, distro)?;
    ensure!(
        notes_os == os,
        "--notes-only edits {os}'s releases, and {} is for {notes_os}; give {os}'s notes",
        path.display()
    );
    ensure!(
        version == tag_version,
        "{tag} is {os} {tag_version}, but {} is the notes of {os} {version}; give {tag}'s notes with \
         --notes-file {}",
        path.display(),
        notes_path(root, &os, &tag_version).display()
    );
    let existing = remote::release_body(remote::REPO, &tag)?;
    let (top_markers, mut bottom_markers) = preserved_body_markers(&existing);
    let sha512 = match option(options, "--dir") {
        Some(dir) => {
            let dir = Path::new(dir);
            let folder_version = release_folder_version(dir)?;
            ensure!(
                folder_version == tag_version,
                "{} holds {os} {folder_version}, but {tag} is {os} {tag_version}; pass --dir with {tag}'s release \
                 folder",
                dir.display()
            );
            super::sha512_file(&super::release_iso(dir)?)?
        }
        None => site_iso_sha512(root, &os, &version, &path)?,
    };
    let limits = load_limits(root)?;
    let security_override = security_gate(root, options)?;
    let mut body = render_body(&notes, &variant.contract.identity.os_name, &limits, &sha512)?;
    if let Some(line) = &security_override {
        bottom_markers.push(line.clone());
    }
    if !top_markers.is_empty() {
        body = format!("{}\n\n{body}", top_markers.join("\n"));
    }
    if !bottom_markers.is_empty() {
        body.push_str(&format!("\n{}\n", bottom_markers.join("\n\n")));
    }
    if flag(options, "--dry-run") {
        println!("{body}");
        println!("---\ndry run: nothing left this machine. This would replace the body of {tag} in {}.", remote::REPO);
        return Ok(());
    }
    step("token", signer::use_publish_token(options, None));
    step("body", remote::set_release_body(remote::REPO, &tag, &body));
    println!("replaced the body of {tag} in {} from {}", remote::REPO, path.display());
    Ok(())
}

/// The lines other commands write into a release body, which a re-render keeps: `withdraw`'s
/// pointer stays at the top, the source gap and `sources --backfill`'s pointers at the end.
fn preserved_body_markers(body: &str) -> (Vec<String>, Vec<String>) {
    let mut top = Vec::new();
    let mut bottom = Vec::new();
    for line in body.lines().map(str::trim_end).filter(|line| !line.is_empty()) {
        if line.starts_with(super::withdraw::WITHDRAWN) || line.starts_with(super::withdraw::KEPT) {
            top.push(line.to_owned());
        } else if line.starts_with(sources::BODY_PREFIX)
            || line.starts_with(sources::MIRROR_BODY_PREFIX)
            || line.starts_with(sources::NOTICE_BODY_PREFIX)
        {
            bottom.push(line.to_owned());
        }
    }
    (top, bottom)
}

/// The GitHub release body of the release being published, from its notes file.
fn body(
    root: &Path,
    distro: &str,
    options: &[(String, String)],
    ctx: &Ctx,
    manifest: &Value,
    security_override: Option<&str>,
) -> Result<String> {
    let version = manifest["version"].as_str().context("release.json has no version")?;
    let path = match option(options, "--notes-file") {
        Some(file) => PathBuf::from(file),
        None => notes_path(root, &ctx.os, version),
    };
    let (os, notes_version, notes) = load_notes(&path, distro)?;
    ensure!(
        os == ctx.os && notes_version == version,
        "{} is the notes of {os} {notes_version}, not the release being published ({} {version}); write this \
         release's notes, or pass --notes-file FILE",
        path.display(),
        ctx.os
    );
    let limits = load_limits(root)?;
    let sha512 = super::sha512_file(&super::release_iso(&ctx.dir)?)?;
    let os_name = distro_contract::load(root, distro)?.contract.identity.os_name;
    let mut text = render_body(&notes, &os_name, &limits, &sha512)?;
    if let Some(line) = security_override {
        text.push_str(&format!("\n{line}\n"));
    }
    Ok(text)
}

/// Read a release notes file and check the shape the body and the website need. Returns its os
/// and version.
fn load_notes(path: &Path, distro: &str) -> Result<(String, String, Value)> {
    let notes: Value = serde_json::from_str(
        &fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("{} is not JSON", path.display()))?;
    ensure!(notes.is_object(), "{} is not a JSON object", path.display());
    let text = |name: &str| -> Result<String> {
        notes[name]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
            .with_context(|| format!("{} has no {name}", path.display()))
    };
    let os = text("os")?;
    let version = text("version")?;
    for name in ["what", "contents", "install", "limits"] {
        ensure!(
            notes[name].as_array().is_some_and(|list| list.iter().all(Value::is_string)),
            "{}: \"{name}\" must be a list of strings",
            path.display()
        );
    }
    ensure!(
        notes["tested"].as_array().is_some_and(|list| !list.is_empty()),
        "{}: \"tested\" is empty, so the release body would claim no tests. Run `cargo xtask release site {distro}` \
         against the build's run manifests (or pass it --tested-from FILE) and publish again",
        path.display()
    );
    ensure!(
        matches!(notes["tested_source"].as_str(), Some("runs" | "hand-checked")),
        "{}: \"tested_source\" must be \"runs\" or \"hand-checked\"; `cargo xtask release site {distro}` writes it \
         with \"tested\"",
        path.display()
    );
    Ok((os, version, notes))
}

/// `docs/website/src/releases/limits.json`.
fn load_limits(root: &Path) -> Result<Value> {
    let path = root.join(super::SITE_NOTES).join("limits.json");
    serde_json::from_str(&fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?)
        .with_context(|| format!("{} is not JSON", path.display()))
}

/// The text of one limit id for one OS.
fn limit_text(limits: &Value, id: &str, os: &str) -> Result<String> {
    let limit = limits.get(id).with_context(|| {
        format!("the limit \"{id}\" is not in docs/website/src/releases/limits.json; add its text there")
    })?;
    let applies = limit["os"].as_array().is_some_and(|list| list.iter().any(|value| value.as_str() == Some(os)));
    let text = match &limit["text"] {
        Value::String(text) => text.clone(),
        Value::Object(texts) => texts.get(os).and_then(Value::as_str).unwrap_or_default().to_owned(),
        _ => String::new(),
    };
    ensure!(
        applies && !text.is_empty(),
        "the limit \"{id}\" has no text for {os} in docs/website/src/releases/limits.json; add it, or drop the id \
         from the notes"
    );
    Ok(text)
}

/// The Markdown body of the GitHub release: the notes file's what, contents and install, every
/// limit's text, the tested runs, the ISO's SHA-512 and the notes page.
fn render_body(notes: &Value, os_name: &str, limits: &Value, iso_sha512: &str) -> Result<String> {
    let os = notes["os"].as_str().unwrap_or_default();
    let version = notes["version"].as_str().unwrap_or_default();
    let list = |name: &str| -> Vec<&str> {
        notes[name]
            .as_array()
            .map(|values| values.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default()
    };

    let mut out = format!("## {os_name} {version}\n\n");
    for paragraph in list("what") {
        out.push_str(paragraph);
        out.push_str("\n\n");
    }
    for (name, title) in [("new", "What is new"), ("fixed", "What was fixed")] {
        let items = list(name);
        if !items.is_empty() {
            out.push_str(&format!("### {title}\n\n"));
            for item in items {
                out.push_str(&format!("- {item}\n"));
            }
            out.push('\n');
        }
    }
    out.push_str("### What is in the ISO\n\n");
    for item in list("contents") {
        out.push_str(&format!("- {item}\n"));
    }
    out.push_str("\n### Install\n\n");
    for (index, item) in list("install").into_iter().enumerate() {
        out.push_str(&format!("{}. {item}\n", index + 1));
    }
    let updating = list("updating");
    if !updating.is_empty() {
        out.push_str("\n### Updating\n\n");
        for item in updating {
            out.push_str(&format!("- {item}\n"));
        }
    }
    out.push_str("\n### Known limits\n\n");
    for id in list("limits") {
        out.push_str(&format!("- {}\n", limit_text(limits, id, os)?));
    }
    if let Some(fixes) = notes["security"].as_array().filter(|values| !values.is_empty()) {
        out.push_str("\n### Security fixes\n\n");
        for fix in fixes {
            let ids = fix["ids"]
                .as_array()
                .map(|ids| ids.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "))
                .unwrap_or_default();
            out.push_str(&format!(
                "- {} {} to {} ({ids})\n",
                fix["name"].as_str().unwrap_or_default(),
                fix["from"].as_str().unwrap_or_default(),
                fix["to"].as_str().unwrap_or_default()
            ));
        }
    }
    out.push_str("\n### Tested\n\n");
    for row in notes["tested"].as_array().into_iter().flatten() {
        let mut label = row["scenario"].as_str().unwrap_or_default().to_owned();
        let mut facts = Vec::new();
        if let Some(mode) = row["mode"].as_str() {
            facts.push(if mode == "ab" { "A/B".to_owned() } else { mode.to_owned() });
        }
        if let Some(flavour) = row["flavour"].as_str() {
            facts.push(flavour.to_owned());
        }
        if !facts.is_empty() {
            label.push_str(&format!(" ({})", facts.join(", ")));
        }
        out.push_str(&format!(
            "- {label}: run {}, finished {}\n",
            row["run"].as_str().unwrap_or_default(),
            row["finished"].as_str().unwrap_or_default()
        ));
    }
    if notes["tested_source"].as_str() == Some("hand-checked") {
        out.push_str("\nChecked by hand from the run logs.\n");
    }
    out.push_str(&format!("\n**ISO SHA-512:** `{iso_sha512}`\n\n"));
    out.push_str(&format!("Release notes: https://levitateos.org/releases/{os}/{version}\n"));
    Ok(out)
}

/// The ISO's SHA-512 as `release site` recorded it in the website's data file.
fn site_iso_sha512(root: &Path, os: &str, version: &str, notes: &Path) -> Result<String> {
    let path = root.join(super::SITE_DATA);
    let data: Value = serde_json::from_str(
        &fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("{} is not JSON", path.display()))?;
    let entry = &data[os];
    ensure!(
        entry["version"] == json!(version),
        "{} holds the {os} release {}, not {version} ({}) so it has no SHA-512 for this release; pass --dir with the \
         release folder that holds its ISO",
        path.display(),
        entry["version"].as_str().unwrap_or("(none)"),
        notes.display()
    );
    entry["iso"]["sha512"]
        .as_str()
        .filter(|sha| !sha.is_empty())
        .map(str::to_owned)
        .with_context(|| {
            format!(
                "{} has no iso.sha512 for {os} {version}; run `cargo xtask release site` again, or pass --dir with the \
                 release folder",
                path.display()
            )
        })
}

/// The security contact gate: `SECURITY.md` sends reporters to private vulnerability reporting and
/// the site publishes `security.txt`, so both must work before a release body points at them.
/// Returns the line `--no-security-contact-check REASON` adds to the body.
fn security_gate(root: &Path, options: &[(String, String)]) -> Result<Option<String>> {
    let provided = option(options, NO_SECURITY_CHECK);
    if let Some(text) = provided {
        ensure!(!text.trim().is_empty(), "{NO_SECURITY_CHECK} needs a reason; it is published");
    }
    let mut problems = Vec::new();
    let endpoint = format!("repos/{SECURITY_REPO}/private-vulnerability-reporting");
    match remote::exec("gh", &["api", &endpoint, "--jq", ".enabled"], None, 60) {
        Ok(text) if text.trim() == "true" => {}
        Ok(text) => problems.push(format!(
            "private vulnerability reporting is off on {SECURITY_REPO} ({endpoint} answers enabled = {}), so \
             SECURITY.md sends reporters to a button that does not exist. Turn it on: gh api -X PUT {endpoint}",
            text.trim()
        )),
        Err(error) => problems.push(format!(
            "cannot read private vulnerability reporting on {SECURITY_REPO} ({}). Check it with gh api {endpoint}, and \
             turn it on with gh api -X PUT {endpoint}",
            first_line(&error)
        )),
    }
    let path = root.join(SECURITY_TXT);
    match fs::read_to_string(&path) {
        Err(error) => problems.push(format!(
            "{} is missing or unreadable ({error}), so reporters have no published security contact. Write it \
             (docs/production-readiness-designs/25-docs-website-truth.md, section 5)",
            path.display()
        )),
        Ok(text) => {
            let mut contact = false;
            let mut expires = None;
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((name, value)) = line.split_once(':') else {
                    continue;
                };
                match name.trim().to_ascii_lowercase().as_str() {
                    "contact" if !value.trim().is_empty() => contact = true,
                    "expires" => expires = Some(value.trim().to_owned()),
                    _ => {}
                }
            }
            if !contact {
                problems.push(format!(
                    "{} has no Contact line, so reporters have no address. Add a Contact: line (RFC 9116)",
                    path.display()
                ));
            }
            match expires {
                None => problems.push(format!(
                    "{} has no Expires line; add one a year ahead (RFC 9116)",
                    path.display()
                )),
                Some(expires) => match super::time::parse(&expires) {
                    None => problems.push(format!(
                        "{}: Expires {expires} is not a date; write it as YYYY-MM-DDTHH:MM:SSZ",
                        path.display()
                    )),
                    Some(seconds) => {
                        let days = (seconds - super::time::now()).div_euclid(super::time::DAY);
                        if days < SECURITY_TXT_MIN_DAYS {
                            problems.push(format!(
                                "{} expires on {expires} ({days} days left); move Expires forward a year",
                                path.display()
                            ));
                        }
                    }
                },
            }
        }
    }
    if problems.is_empty() {
        return Ok(None);
    }
    let reason = provided.map(str::trim).unwrap_or_default();
    if reason.is_empty() {
        bail!(
            "security reporting is not ready, so a release body would point reporters at it:\n  - {}\nPass \
             {NO_SECURITY_CHECK} \"<reason>\" to publish anyway; the reason goes into the release body",
            problems.join("\n  - ")
        );
    }
    eprintln!(
        "[warn] publishing with security reporting not ready because of {NO_SECURITY_CHECK} {reason}:\n  - {}",
        problems.join("\n  - ")
    );
    Ok(Some(format!("> Security contact check overridden ({NO_SECURITY_CHECK}): {reason}")))
}
