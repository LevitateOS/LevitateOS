//! `release refresh` (re-sign the channels before they expire) and `release status`.

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

use super::keys::{self, PubKey};
use super::publish::{self, Current};
use super::programs::{self, List};
use super::remote;
use super::signer::{self, Signing};
use super::{SIGNING_FLAGS, SIGNING_VALUED, option, step, time};

/// The OS names of `which`: `all`, an os-release ID, or a distro id of `distro/variants/`.
fn oses(root: &Path, which: Option<&str>) -> Result<Vec<String>> {
    match which {
        None | Some("all") => Ok(super::OSES.iter().map(|s| s.to_string()).collect()),
        Some(os) if super::OSES.contains(&os) => Ok(vec![os.to_owned()]),
        Some(distro) => {
            let bundle = distro_contract::load(root, distro)
                .with_context(|| format!("{distro} is neither levitateos, acornos, emberos, bloodloss, all nor a distro id"))?;
            Ok(vec![bundle.contract.identity.os_id.clone()])
        }
    }
}

/// The current channel without what only a channel carries: the release's own manifest.
fn release_manifest(channel: &Value) -> Value {
    let mut copy = channel.clone();
    if let Some(object) = copy.as_object_mut() {
        object.remove("channel");
        object.remove("app_updates");
    }
    copy
}

/// The release asset `release.json` of the release the channel shows, as JSON.
pub(super) fn release_asset(os: &str, serial: u64) -> Result<Value> {
    let url = format!("https://github.com/{}/releases/download/{os}-{serial}/release.json", remote::REPO);
    let bytes = remote::fetch_url(&url)?.with_context(|| format!("{url} does not exist"))?;
    serde_json::from_slice(&bytes).with_context(|| format!("{url} is not JSON"))
}

/// One OS's channel, checked before it is re-signed.
pub(super) struct Refresh {
    pub os: String,
    pub current: Current,
    /// The signed list of program updates, once a release came with one.
    pub list: Option<List>,
    trusted_now: Vec<PubKey>,
    own: Vec<PubKey>,
    pub file: PathBuf,
}

pub(super) fn check_current(root: &Path, os: &str, folder: &Path) -> Result<Refresh> {
    let current = publish::current_channel(os)?
        .with_context(|| format!("{} has no channel for {os}; `release publish` makes the first one", remote::REPO))?;
    let trusted_now = publish::current_trust(root, &current)?;
    let serial = current.serial();
    let asset = release_asset(os, serial)?;
    ensure!(
        release_manifest(&current.manifest) == release_manifest(&asset),
        "channels/{os}/stable.json differs from the release.json of {os}-{serial} in more than `channel` and `app_updates`; \
         refresh only re-signs a channel that points at a published release (look at both before going on)"
    );
    // The release's asset says nothing about its app updates, so only a signature by a key of this
    // tree that is not withdrawn vouches for them. current_revoked is a network read: ask only here.
    if current.manifest.get("app_updates").is_some() {
        let committed = keys::committed(root)?;
        let revoked = publish::current_revoked(root)?;
        let trusted = keys::signers(&committed, &current.bytes, &current.sig)
            .into_iter()
            .any(|key| !revoked.iter().any(|r| r.raw == key.raw));
        ensure!(
            trusted,
            "channels/{os}/stable.json carries app updates and no key of {} that is still trusted signed it; \
             find out who wrote them. The next `release publish` drops them",
            keys::KEYS_DIR
        );
    }
    let own = keys::from_manifest(&current.manifest)?;
    // A release from before `keys` was recorded (1.0): its systems trust what verifies its channel.
    let own = if own.is_empty() { trusted_now.clone() } else { own };
    let list = programs::current(root, os)?;
    if let Some(list) = &list {
        ensure!(
            list.value["serial"] == serde_json::json!(serial),
            "{} is of serial {}, and the channel is at {serial}; `release publish` pushes both in one go, so look at what happened",
            programs::path(os),
            list.value["serial"]
        );
    }
    Ok(Refresh {
        list,
        file: folder.join(os).join("stable.json"),
        os: os.to_owned(),
        current,
        trusted_now,
        own,
    })
}

pub fn refresh(args: &[String]) -> Result<()> {
    let mut valued = vec!["--prepare", "--signatures"];
    valued.extend(SIGNING_VALUED);
    let (positional, options) = super::parse(args, &valued, &SIGNING_FLAGS)?;
    ensure!(positional.len() == 1, "refresh needs an OS or `all`\n\n{}", super::USAGE);
    let root = crate::util::repo::repo_root()?;
    let prepare = option(&options, "--prepare").map(PathBuf::from);
    let signatures = option(&options, "--signatures").map(PathBuf::from);
    ensure!(!(prepare.is_some() && signatures.is_some()), "--prepare and --signatures are two separate runs");
    let scratch = tempfile::tempdir()?;
    let folder = prepare.clone().or(signatures.clone()).unwrap_or_else(|| scratch.path().to_owned());

    let checked: Vec<Refresh> = step(
        "current",
        oses(&root, Some(&positional[0]))?.iter().map(|os| check_current(&root, os, &folder)).collect(),
    );

    let signing = if let Some(dir) = &signatures {
        step(
            "signatures",
            (|| {
                super::check_sums(dir)?;
                for r in &checked {
                    let (bytes, prepared) = r.prepared()?;
                    let fresh = super::manifest_bytes(&super::channel_copy(&r.current.manifest, &prepared["channel"])?)?;
                    ensure!(fresh == bytes, "{} is not the current {} channel with a new channel object; prepare again", r.file.display(), r.os);
                    if let Some(next) = r.next_list(&root)? {
                        programs::prepared(&programs::file_in(&folder, &r.os), next)?;
                    }
                }
                Ok(())
            })(),
        );
        None
    } else {
        let channel = super::new_channel_object();
        for r in &checked {
            let bytes = super::manifest_bytes(&super::channel_copy(&r.current.manifest, &channel)?)?;
            fs::create_dir_all(r.file.parent().unwrap())?;
            fs::write(&r.file, bytes)?;
            if let Some(next) = r.next_list(&root)? {
                fs::write(programs::file_in(&folder, &r.os), programs::bytes(&next)?)?;
            }
        }
        let files: Vec<PathBuf> = checked.iter().flat_map(|r| r.files(&folder)).collect();
        if prepare.is_some() {
            let names = files.iter().map(|file| Ok(file.strip_prefix(&folder)?.to_string_lossy().into_owned())).collect::<Result<Vec<_>>>()?;
            super::write_sums(&folder, &names.iter().map(String::as_str).collect::<Vec<_>>())?;
            println!(
                "prepared in {}. On the offline machine run\n  levitate-release-key sign KEY.age {}\nthen bring the folder \
                 back and run\n  cargo xtask release refresh {} --signatures {}",
                folder.display(),
                files.iter().map(|file| file.display().to_string()).collect::<Vec<_>>().join(" "),
                positional[0],
                folder.display()
            );
            return Ok(());
        }
        let signing = step("signer", Signing::from_options(&options));
        step("sign", signing.sign(&files).map(|_| ()));
        Some(signing)
    };
    verify(&root, &checked, &folder);
    step("token", signer::use_publish_token(&options, signing.as_ref()));
    push(&root, &checked, &folder)
}

impl Refresh {
    /// The list with new dates and the next number.
    fn next_list(&self, root: &Path) -> Result<Option<Value>> {
        self.list.as_ref().map(|list| programs::next(root, &self.os, Some(list), self.current.serial(), "", None)).transpose()
    }

    /// The files to sign.
    fn files(&self, folder: &Path) -> Vec<PathBuf> {
        let list = self.list.as_ref().map(|_| programs::file_in(folder, &self.os));
        std::iter::once(self.file.clone()).chain(list).collect()
    }

    /// The channel file a `--prepare` run wrote, signed since: its bytes and what they say.
    fn prepared(&self) -> Result<(Vec<u8>, Value)> {
        let bytes = fs::read(&self.file)?;
        let prepared: Value = serde_json::from_slice(&bytes)?;
        let issued = prepared["channel"]["issued"].as_str().and_then(time::parse).context("no channel.issued")?;
        ensure!(
            time::now() - issued <= super::PREPARED_MAX_AGE_DAYS * time::DAY,
            "the prepared {} channel was issued more than {} days ago; prepare and sign again",
            self.os,
            super::PREPARED_MAX_AGE_DAYS
        );
        let sig = super::sig_path(&self.file);
        ensure!(sig.is_file(), "{} is missing; sign the folder first", sig.display());
        Ok((bytes, prepared))
    }
}

/// Step `verify`: systems on each channel's release accept the signed files.
fn verify(root: &Path, checked: &[Refresh], folder: &Path) {
    step(
        "verify",
        (|| {
            let revoked = publish::current_revoked(root)?;
            for r in checked {
                let bytes = fs::read(&r.file)?;
                let sig = fs::read_to_string(super::sig_path(&r.file))?;
                publish::check_signature(&format!("{} stable.json", r.os), &bytes, &sig, &r.own, Some(&r.trusted_now), &revoked)?;
                keys::require_one_line_before_cutoff(root, &sig, &format!("{} stable.json.sig", r.os))?;
                if r.list.is_some() {
                    verify_list(root, r, &programs::file_in(folder, &r.os))?;
                }
            }
            Ok(())
        })(),
    );
}

/// Systems on the release accept the signed list `file`.
pub(super) fn verify_list(root: &Path, r: &Refresh, file: &Path) -> Result<()> {
    let sig = fs::read_to_string(super::sig_path(file))?;
    let revoked = publish::current_revoked(root)?;
    publish::check_signature(&format!("{} list of program updates", r.os), &fs::read(file)?, &sig, &r.own, Some(&r.trusted_now), &revoked)
}

/// Push each signed channel file with its list, and read them back.
fn push(root: &Path, checked: &[Refresh], folder: &Path) -> Result<()> {
    for r in checked {
        let serial = r.current.serial();
        let list = r.list.as_ref().map(|_| programs::file_in(folder, &r.os));
        step(
            &format!("channel {}", r.os),
            publish::push_channel(&r.os, &r.file, list.as_deref(), &format!("Channel stable: refresh {} (serial {serial})", r.os), serial),
        );
        let bytes = fs::read(&r.file)?;
        step(&format!("read back {}", r.os), publish::read_back(root, &r.os, &bytes));
        if let Some(list) = &list {
            step(&format!("read back the programs of {}", r.os), programs::read_back(root, &r.os, &fs::read(list)?));
        }
        let manifest: Value = serde_json::from_slice(&bytes)?;
        println!(
            "refresh {} done (serial {serial}): issued {}, expires {}",
            r.os,
            manifest["channel"]["issued"].as_str().unwrap_or(""),
            manifest["channel"]["expires"].as_str().unwrap_or("")
        );
    }
    Ok(())
}

/// What `status` says of the list of program updates.
fn list_status(os: &str, list: &List, keys: &[PubKey], serial: u64, failed: &mut Vec<String>) {
    println!("  {}", programs::summary(list));
    let signers = keys::signers(keys, &list.bytes, &list.sig);
    match signers.is_empty() {
        true => failed.push(format!("{os}: the signature of the list of program updates does not verify")),
        false => println!("    signer: {}", signers.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")),
    }
    if list.value["serial"] != serde_json::json!(serial) {
        failed.push(format!("{os}: the list of program updates is of serial {}, and the channel is at {serial}", list.value["serial"]));
    }
    let date = |name: &str| list.value[name].as_str().unwrap_or("?").to_owned();
    let days = time::parse(&date("expires")).map_or(-1, |until| (until - time::now()).div_euclid(time::DAY));
    println!("    issued {}, expires {}, {days} day(s) left", date("issued"), date("expires"));
    if days < super::STATUS_MIN_DAYS {
        failed.push(format!("{os}: {days} day(s) left for the program updates; run `cargo xtask release refresh {os}`"));
    }
    println!("    read by systems at {}", remote::raw_url(&programs::path(os)));
}

pub fn status(args: &[String]) -> Result<()> {
    let (positional, _) = super::parse(args, &[], &[])?;
    ensure!(positional.len() <= 1, "{}", super::USAGE);
    let root = crate::util::repo::repo_root()?;
    let committed = keys::committed(&root)?;
    let mut failed = Vec::new();
    for os in oses(&root, positional.first().map(String::as_str))? {
        println!("{os}:");
        let Some(current) = publish::current_channel(&os)? else {
            println!("  no channel yet");
            continue;
        };
        let manifest = &current.manifest;
        let candidates = keys::union(&committed, &keys::from_manifest(manifest)?);
        let signers = keys::signers(&candidates, &current.bytes, &current.sig);
        println!(
            "  serial {}, version {}",
            current.serial(),
            manifest["version"].as_str().unwrap_or("")
        );
        if signers.is_empty() {
            println!("  signer: none of the committed keys verifies it");
            failed.push(format!("{os}: the channel's signature does not verify"));
        } else {
            println!(
                "  signer: {} ({} signature line(s))",
                signers.iter().map(|k| k.name.as_str()).collect::<Vec<_>>().join(", "),
                keys::sig_lines(&current.sig).map(|l| l.len()).unwrap_or(0)
            );
        }
        let issued = manifest["channel"]["issued"].as_str();
        let expires = manifest["channel"]["expires"].as_str();
        match (issued, expires.and_then(time::parse)) {
            (Some(issued), Some(until)) => {
                let days = (until - time::now()).div_euclid(time::DAY);
                println!("  issued {issued}, expires {}, {days} day(s) left", expires.unwrap_or(""));
                if days < super::STATUS_MIN_DAYS {
                    failed.push(format!("{os}: {days} day(s) left; run `cargo xtask release refresh all`"));
                }
            }
            _ => {
                println!("  no channel object (issued, expires): systems report it as stale");
                failed.push(format!("{os}: the channel carries no expiry date; run `cargo xtask release refresh {os}`"));
            }
        }
        match programs::read(&os)? {
            Some(list) => list_status(&os, &list, &candidates, current.serial(), &mut failed),
            // Releases up to 1.3 have the updates in the channel file, and no list.
            None => {
                let old: Vec<String> = programs::offered(manifest, None).iter().map(|(name, version)| format!("{name} {version}")).collect();
                println!("  program updates: no list yet; in the channel file: {}", if old.is_empty() { "none".into() } else { old.join(", ") });
            }
        }
        println!("  read by systems at {}", remote::raw_url(&publish::channel_path(&os)));
        if keys::cutoff(&root)?.is_some() {
            match keys::bridge_serial(&root, &os)? {
                Some(serial) => {
                    let tag = format!("{os}-{serial}");
                    let name = match remote::assets(&tag)? {
                        Some(assets) if assets.iter().any(|a| a.name == "bridge.json") => "bridge.json",
                        _ => "release.json",
                    };
                    let url = format!("https://github.com/{}/releases/download/{tag}/{name}", remote::REPO);
                    println!("  bridge for 1.0 systems: sudo env RECUPDATE_CHANNEL_URL={url} recupdate apply");
                    println!("                          sudo env RECUPDATE_CHANNEL_URL={url} recab update");
                }
                None => println!(
                    "  bridge: the cut-off is set but no `Bridge {os}: <serial>` line is in {}/README.md",
                    keys::KEYS_DIR
                ),
            }
        }
    }
    match remote::repo_file("channels/revoked.json")? {
        Some(bytes) => {
            let list: Value = serde_json::from_slice(&bytes).context("channels/revoked.json is not JSON")?;
            println!(
                "withdrawn keys: serial {}, dated {}, {} key(s)",
                list["serial"],
                list["date"].as_str().unwrap_or(""),
                list["revoked"].as_array().map(Vec::len).unwrap_or(0)
            );
        }
        None => println!("withdrawn keys: no channels/revoked.json published"),
    }
    if !failed.is_empty() {
        bail!("{}", failed.join("\n"));
    }
    Ok(())
}
