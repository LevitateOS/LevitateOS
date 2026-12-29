//! The signed list of program updates of an OS, `channels/<os>/programs/index.json` with its
//! `.sig`, and the recipes beside it (docs/release-engineering.md, section 10).
//!
//! `publish` makes the first one, in the same push as the release and its channel. `app-update`
//! puts a program in; `publish` and `refresh` renew it with everything it has. Every list has a
//! number one above the one before. Its `commit` is one of `LevitateOS/releases` in which each
//! recipe is as the list says, so that a recipe is there before a list names it.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

use super::own_update::Package;
use super::remote::{self, Clone};
use super::{keys, publish, time};

/// The name a run signs the list under, beside the channel's `stable.json`.
pub const FILE: &str = "programs.json";
/// `resign` and `revoke` name the list of `<os>` as `<os>-programs`.
pub const TAG: &str = "-programs";
/// Recipe reads no larger list (`PROGRAMS_LIMIT` in tools/recipe/signed).
const LIMIT: usize = 1024 * 1024;

/// A published list.
#[derive(Clone)]
pub struct List {
    pub bytes: Vec<u8>,
    pub sig: String,
    pub value: Value,
}

/// The folder of the list and its recipes in the releases repository.
pub fn folder(os: &str) -> String {
    format!("channels/{os}/programs")
}

pub fn path(os: &str) -> String {
    format!("{}/index.json", folder(os))
}

/// The published list of `os` as it is; None before its first release that has one.
pub fn read(os: &str) -> Result<Option<List>> {
    let path = path(os);
    let Some(bytes) = remote::repo_file(&path)? else {
        return Ok(None);
    };
    let sig = remote::repo_file(&format!("{path}.sig"))?
        .with_context(|| format!("{} has {path} but no {path}.sig", remote::REPO))?;
    let value: Value = serde_json::from_slice(&bytes).with_context(|| format!("{path} is not JSON"))?;
    ensure!(value["kind"] == "programs" && value["os"] == json!(os), "{path} is not the list of program updates of {os}");
    Ok(Some(List { bytes, sig: String::from_utf8(sig).with_context(|| format!("{path}.sig is not text"))?, value }))
}

/// [`read`], and a key of this tree that is not withdrawn signed it: what is signed anew is only
/// what we wrote.
pub fn current(root: &Path, os: &str) -> Result<Option<List>> {
    let Some(list) = read(os)? else {
        return Ok(None);
    };
    let committed = keys::committed(root)?;
    let revoked = publish::current_revoked(root)?;
    ensure!(
        keys::signers(&committed, &list.bytes, &list.sig).into_iter().any(|key| !revoked.iter().any(|r| r.raw == key.raw)),
        "no key of {} that is still trusted signed {}; find out who wrote it",
        keys::KEYS_DIR,
        path(os)
    );
    Ok(Some(list))
}

impl List {
    pub fn number(&self) -> u64 {
        self.value["number"].as_u64().unwrap_or(0)
    }

    pub fn entries(&self) -> &[Value] {
        self.value["recipes"].as_array().map(Vec::as_slice).unwrap_or_default()
    }

    pub fn entry(&self, name: &str) -> Option<&Value> {
        self.entries().iter().find(|entry| entry["name"] == json!(name))
    }

    /// The recipe or pins file `file` of an update, as the list names it.
    pub fn file(&self, file: &str) -> Result<String> {
        let named = self
            .entries()
            .iter()
            .flat_map(|entry| entry["files"].as_array().into_iter().flatten())
            .find(|named| named["path"] == json!(file))
            .with_context(|| format!("the list of program updates names no {file}"))?;
        let commit = self.value["commit"].as_str().context("the list names no commit")?;
        let os = self.value["os"].as_str().context("the list names no OS")?;
        let url = remote::raw_url_at(commit, &format!("{}/{file}", folder(os)));
        let bytes = remote::fetch_url(&url)?.with_context(|| format!("{url} is not there"))?;
        ensure!(json!(super::sha256(&bytes)) == named["sha256"], "{url} is not the file the list names");
        String::from_utf8(bytes).with_context(|| format!("{url} is not text"))
    }
}

/// The next list of `os` after `old`, issued now: `serial` is the newest release. With `new`, that
/// entry takes the place of the program's earlier one, and `commit` has its recipe; without it,
/// `commit` counts for a first list only.
pub fn next(root: &Path, os: &str, old: Option<&List>, serial: u64, commit: &str, new: Option<Value>) -> Result<Value> {
    let mut recipes = old.map(|old| old.entries().to_vec()).unwrap_or_default();
    let commit = match (old, &new) {
        (Some(old), None) => old.value["commit"].clone(),
        _ => json!(commit),
    };
    if let Some(new) = new {
        recipes.retain(|entry| entry["name"] != new["name"]);
        recipes.push(new);
        recipes.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    }
    let source = match old {
        Some(old) => old.value["source"].clone(),
        None => {
            let name = super::variant_of(root, os)?.contract.identity.os_name;
            json!({
                "name": "system",
                "title": name,
                "about": format!("Updates of the programs of {name}"),
                "address": format!("https://github.com/{}", remote::REPO),
                "keeper": "LevitateOS",
                "uses": [],
            })
        }
    };
    let channel = super::new_channel_object();
    Ok(json!({
        "schema_version": 1,
        "kind": "programs",
        "os": os,
        "number": old.map_or(0, List::number) + 1,
        "serial": serial,
        "issued": channel["issued"],
        "expires": channel["expires"],
        "source": source,
        "commit": commit,
        "recipes": recipes,
    }))
}

pub fn bytes(list: &Value) -> Result<Vec<u8>> {
    let bytes = super::manifest_bytes(list)?;
    ensure!(bytes.len() <= LIMIT, "the list of program updates would be {} bytes; Recipe reads at most {LIMIT}", bytes.len());
    Ok(bytes)
}

/// The list a `--prepare` run wrote into `file`, signed since: not too old, and exactly what
/// `fresh` is but for its dates.
pub fn prepared(file: &Path, mut fresh: Value) -> Result<Vec<u8>> {
    let bytes = fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    let prepared: Value = serde_json::from_slice(&bytes)?;
    let issued = prepared["issued"].as_str().and_then(time::parse).context("the prepared list has no date")?;
    ensure!(
        time::now() - issued <= super::PREPARED_MAX_AGE_DAYS * time::DAY,
        "{} was made more than {} days ago; prepare and sign again",
        file.display(),
        super::PREPARED_MAX_AGE_DAYS
    );
    for field in ["issued", "expires"] {
        fresh[field] = prepared[field].clone();
    }
    ensure!(self::bytes(&fresh)? == bytes, "{} is not what would be signed now; prepare and sign again", file.display());
    let sig = super::sig_path(file);
    ensure!(sig.is_file(), "{} is missing; sign the folder first", sig.display());
    Ok(bytes)
}

/// Put the signed list `file` into `clone`, to be pushed: right after the one that is there.
pub fn put(clone: &Clone, os: &str, file: &Path) -> Result<()> {
    let ours: Value = serde_json::from_slice(&fs::read(file)?)?;
    let number = |list: &Value| list["number"].as_u64().unwrap_or(0);
    let target = clone.dir.join(path(os));
    let there: u64 = match fs::read(&target) {
        Ok(bytes) => number(&serde_json::from_slice(&bytes)?),
        Err(_) => 0,
    };
    ensure!(
        number(&ours) == there + 1,
        "the list of program updates has number {there} now, and this one has {}, not {}; run the command again",
        number(&ours),
        there + 1
    );
    fs::create_dir_all(target.parent().context("no folder")?)?;
    fs::copy(file, &target)?;
    fs::copy(super::sig_path(file), super::sig_path(&target))?;
    Ok(())
}

/// The line `release status` prints of the updates in the list.
pub fn summary(list: &List) -> String {
    let field = |entry: &Value, name: &str| entry[name].as_str().unwrap_or("?").to_owned();
    let programs: Vec<String> = list
        .entries()
        .iter()
        .map(|e| format!("{} {} ({}, from serial {})", field(e, "name"), field(e, "version"), field(e, "date"), e["min_serial"]))
        .collect();
    let what = if programs.is_empty() { "none".to_owned() } else { programs.join(", ") };
    format!("program updates: number {}, for serial {}: {what}", list.number(), list.value["serial"])
}

/// What systems were offered between releases, as name and version of its package: by the list,
/// and by the channel file of a release up to 1.3 (`app_updates`), which had them before the list.
pub fn offered(channel: &Value, list: Option<&List>) -> Vec<(String, String)> {
    let mut offered = Vec::new();
    for app in ["apps", "more"].iter().flat_map(|name| channel["app_updates"][*name].as_array().into_iter().flatten()) {
        let pins = old_pins(app).and_then(|pins| super::own_update::package_version("", Some(pins)));
        let version = app["version"].as_str().map(str::to_owned).or(pins).or(app["app_version"].as_str().map(str::to_owned));
        if let (Some(name), Some(version)) = (app["name"].as_str(), version) {
            offered.push((name.to_owned(), version));
        }
    }
    for entry in list.into_iter().flat_map(List::entries) {
        if let (Some(name), Some(version)) = (entry["name"].as_str(), entry["version"].as_str()) {
            offered.push((name.to_owned(), version.to_owned()));
        }
    }
    offered
}

/// The pins file in an entry of `app_updates`.
pub fn old_pins(app: &Value) -> Option<&str> {
    app["files"].as_array()?.iter().find(|file| file["path"].as_str().is_some_and(|path| path.ends_with(".pins")))?["text"].as_str()
}

/// Where a run keeps the list to sign.
pub fn file_in(folder: &Path, os: &str) -> PathBuf {
    folder.join(os).join(FILE)
}

/// The recipes `entry` names are in the clone as it says.
pub fn has_files(clone: &Clone, os: &str, entry: &Value) -> Result<()> {
    for named in entry["files"].as_array().into_iter().flatten() {
        let file = named["path"].as_str().context("a file without a name")?;
        let path = clone.dir.join(folder(os)).join(file);
        ensure!(path.is_file() && json!(super::sha256_file(&path)?) == named["sha256"], "{} is not the file the list names", path.display());
    }
    Ok(())
}

/// Upload the archive at `url`, one of `own_programs`, from `folder`, unless it is there. Any other
/// address has its file already.
pub fn upload_archive(url: &str, sha256: &str, folder: &Path) -> Result<()> {
    let Some((repo, tag, name)) = own_archive(url) else {
        return Ok(());
    };
    let there = remote::assets_in(repo, tag)?;
    if let Some(asset) = there.iter().flatten().find(|asset| asset.name == name) {
        ensure!(asset.sha256() == Some(sha256), "{repo} has another {name} in {tag}; look at it");
        eprintln!("[info] {url} is there already");
        return Ok(());
    }
    let file = folder.join(name);
    ensure!(file.is_file() && super::sha256_file(&file)? == sha256, "{} is not the archive the recipe names", file.display());
    if there.is_none() {
        remote::create_release_in(repo, tag, "One program of LevitateOS, as its recipe installs it.")?;
    }
    remote::upload_in(repo, tag, &file)
}

/// The repository, release and name of an archive `distro_builder::own_programs` made.
fn own_archive(url: &str) -> Option<(&str, &str, &str)> {
    let (repo, rest) = url.strip_prefix("https://github.com/")?.split_once("/releases/download/")?;
    let (tag, name) = rest.split_once('/')?;
    tag.starts_with("own-").then_some((repo, tag, name))
}

/// The archives of the programs in the release's `recipes`, as address and SHA-256, each of them in
/// the release's folder `archives`.
pub fn release_archives(recipes: &Path, archives: &Path) -> Result<Vec<(String, String)>> {
    let mut found = Vec::new();
    for program in distro_builder::own_programs::PROGRAMS {
        let name = program.name;
        let package = Package::released(recipes, "this release", name)?.with_context(|| format!("this release has no package {name}"))?;
        let (url, sha256) = super::own_update::filled_archive(&package.recipe).with_context(|| format!("{name}.rhai of this release names no archive of ours"))?;
        let (_, _, file) = own_archive(url).with_context(|| format!("{name}.rhai names {url}"))?;
        let path = archives.join(file);
        ensure!(path.is_file() && super::sha256_file(&path)? == sha256, "{} is not the archive {name}.rhai names", path.display());
        found.push((url.to_owned(), sha256.to_owned()));
    }
    Ok(found)
}

/// `main` serves the pushed list, for up to 5 minutes, as `publish::read_back` for a channel.
pub fn read_back(root: &Path, os: &str, expected: &[u8]) -> Result<()> {
    let url = remote::raw_url(&path(os));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(300);
    loop {
        if let (Some(bytes), Some(sig)) = (remote::fetch_url(&url)?, remote::fetch_url(&format!("{url}.sig"))?)
            && bytes == expected
            && let Some(signer) = keys::signer(&keys::committed(root)?, &bytes, &String::from_utf8_lossy(&sig))
        {
            eprintln!("[info] {url} serves the new list, signed by {}", signer.name);
            return Ok(());
        }
        if std::time::Instant::now() > deadline {
            bail!("{url} does not serve the new list after 5 minutes; check it later with `cargo xtask release status {os}`");
        }
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
}
