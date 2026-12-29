//! The source store (docs/production-readiness-designs/04-source-and-licence-compliance.md,
//! sections 1 and 6): `release sources`, `release sources-check` and the source steps of
//! `release publish`.
//!
//! The store is the public repository `LevitateOS/sources`: its files are GitHub release assets
//! in "bucket" releases (`bucket-<os>-<serial>`, then `-2`, `-3` ...), and its git content is a
//! README and `index.tsv`, one line per stored copy (`sha256 size asset bucket first-release`).
//! The build collects every source into the builder store `.artifacts/store/sha256/<sha256>` and
//! writes `sources.json` with the exact mirror URL each entry gets; `SOURCES.txt` names those
//! URLs and is signed with the release. Here each URL is made true: an asset missing from the
//! bucket its URL names is uploaded there (even when the same bytes sit in another bucket), its
//! line is added to `index.tsv`, and every URL is HEAD-checked for status 200 and its size.

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::remote::{self, Asset};
use super::{flag, option, parse, step};

/// The source store's repository and where its assets are served.
pub const REPO: &str = "LevitateOS/sources";
pub const ASSET_BASE: &str = "https://github.com/LevitateOS/sources/releases/download";
const INDEX_RAW: &str = "https://raw.githubusercontent.com/LevitateOS/sources/main/index.tsv";
pub const INDEX_HEADER: &str = "# sha256\tsize\tasset\tbucket\tfirst-release";
/// A file over 2 GiB is uploaded as parts of 2000000000 bytes, `<asset>.part-01` ...
const SPLIT_OVER: u64 = 2_147_483_648;
const PART_BYTES: u64 = 2_000_000_000;
/// GitHub's cap on the assets of one release.
const BUCKET_LIMIT: usize = 1000;
/// The local copy of `index.tsv` the build reads.
const LOCAL_INDEX: &str = ".artifacts/sources/index.tsv";
const STORE: &str = ".artifacts/store/sha256";
/// The collection the build writes into the release run directory.
pub const SOURCES_JSON: &str = "sources.json";
/// The unsigned source list `--backfill` adds to an old release.
const MIRROR_LIST: &str = "SOURCES-MIRROR.txt";
/// The unsigned third-party notice `--backfill` adds to an old release.
const NOTICE: &str = distro_builder::notices::NOTICE_FILE;
/// The first words of the line `--promote-without-sources` writes into the GitHub release body,
/// so a later `--notes-only` keeps it.
pub(super) const BODY_PREFIX: &str = "Source gap:";
/// The first words of the line `--backfill` writes into the body for `MIRROR_LIST`.
pub(super) const MIRROR_BODY_PREFIX: &str = "Source mirror:";
/// The first words of the line `--backfill` writes into the body for `NOTICE`.
pub(super) const NOTICE_BODY_PREFIX: &str = "Third-party notices:";

fn os_of(distro: &str) -> Result<&'static str> {
    match distro {
        "levitate" => Ok("levitateos"),
        "acorn" => Ok("acornos"),
        "ember" => Ok("emberos"),
        "bloodloss" => Ok("bloodloss"),
        other => bail!("unknown distro {other:?}; the distros are levitate, acorn, ember and bloodloss"),
    }
}

fn distro_of(os: &str) -> Result<&'static str> {
    match os {
        "levitateos" => Ok("levitate"),
        "acornos" => Ok("acorn"),
        "emberos" => Ok("ember"),
        "bloodloss" => Ok("bloodloss"),
        other => bail!("unknown system {other:?}; the systems are levitateos, acornos, emberos and bloodloss"),
    }
}

// ---------------------------------------------------------------- sources.json

#[derive(Deserialize)]
struct Entry {
    name: String,
    version: String,
    sha256: String,
    size: u64,
    #[serde(default)]
    store: String,
    #[serde(default)]
    parts: u64,
    mirror_url: String,
}

impl Entry {
    fn label(&self) -> String {
        format!("{} {}", self.name, self.version)
    }
}

/// `sources.json` (schema 1), written by the build (or by `sources backfill`).
#[derive(Deserialize)]
pub struct Collection {
    schema: u32,
    os: String,
    serial: u64,
    complete: bool,
    #[serde(default)]
    skipped: bool,
    #[serde(default)]
    missing: Vec<String>,
    #[serde(default)]
    licences_complete: bool,
    #[serde(default)]
    licence_gaps: Vec<String>,
    entries: Vec<Entry>,
}

impl Collection {
    fn read(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let collection: Self = serde_json::from_str(&text).with_context(|| format!("{} is not a sources.json", path.display()))?;
        ensure!(collection.schema == 1, "{} has schema {}; this xtask reads schema 1", path.display(), collection.schema);
        Ok(collection)
    }

    fn label(&self) -> String {
        format!("{}-{}", self.os, self.serial)
    }

    /// Why the collection is not whole, one line each (empty when it is).
    fn incomplete(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if self.skipped {
            lines.push("the release was built with --no-sources, so no source was collected".to_owned());
        } else if !self.complete {
            if self.missing.is_empty() {
                lines.push("sources.json says complete: false".to_owned());
            }
            lines.extend(self.missing.iter().cloned());
        }
        lines
    }
}

// ---------------------------------------------------------------- copies and buckets

/// One asset a mirror URL names: a whole file, or one part of a split file.
#[derive(Clone)]
struct Copy {
    entry: usize,
    bucket: String,
    asset: String,
    size: u64,
    url: String,
    /// The part's index (0-based) for a split file.
    part: Option<u64>,
}

fn part_size(total: u64, index: u64) -> u64 {
    PART_BYTES.min(total - index * PART_BYTES)
}

/// `<bucket>` and `<asset>` of a mirror URL.
fn split_url(url: &str) -> Result<(String, String)> {
    let rest = url
        .strip_prefix(ASSET_BASE)
        .and_then(|r| r.strip_prefix('/'))
        .with_context(|| format!("{url} is not an asset of {REPO} ({ASSET_BASE}/<bucket>/<asset>)"))?;
    let (bucket, asset) = rest.split_once('/').with_context(|| format!("{url} names no asset"))?;
    ensure!(!bucket.is_empty() && !asset.is_empty() && !asset.contains('/'), "{url} is not <bucket>/<asset>");
    Ok((bucket.to_owned(), asset.to_owned()))
}

/// Every asset the collection's mirror URLs name.
fn copies(collection: &Collection) -> Result<Vec<Copy>> {
    let mut all = Vec::new();
    for (index, entry) in collection.entries.iter().enumerate() {
        let urls: Vec<&str> = entry.mirror_url.split(',').map(str::trim).filter(|u| !u.is_empty()).collect();
        ensure!(!urls.is_empty(), "sources.json: {} has no mirror_url", entry.label());
        let parts = if entry.size > SPLIT_OVER { entry.size.div_ceil(PART_BYTES) } else { 0 };
        ensure!(
            entry.parts == parts,
            "sources.json: {} says parts {}, but {} bytes make {parts}; collect it again",
            entry.label(),
            entry.parts,
            entry.size
        );
        let urls: Vec<String> = if parts > 0 && urls.len() == 1 && !urls[0].contains(".part-") {
            (1..=parts).map(|k| format!("{}.part-{k:02}", urls[0])).collect()
        } else {
            urls.into_iter().map(str::to_owned).collect()
        };
        ensure!(
            urls.len() as u64 == parts.max(1),
            "sources.json: {} names {} mirror URLs for {} part(s)",
            entry.label(),
            urls.len(),
            parts.max(1)
        );
        for (k, url) in urls.into_iter().enumerate() {
            let (bucket, asset) = split_url(&url)?;
            let (size, part) = if parts > 0 { (part_size(entry.size, k as u64), Some(k as u64)) } else { (entry.size, None) };
            all.push(Copy { entry: index, bucket, asset, size, url, part });
        }
    }
    Ok(all)
}

/// The assets of each bucket, asked once (`None`: the bucket release does not exist).
#[derive(Default)]
struct Buckets(BTreeMap<String, Option<Vec<Asset>>>);

/// What a bucket holds under a copy's name.
enum Held {
    Absent,
    /// The name, the size and GitHub's SHA-256 digest match.
    Good,
    /// Something else is there: why it does not match.
    Other(String),
}

impl Buckets {
    fn listing(&mut self, bucket: &str) -> Result<&mut Option<Vec<Asset>>> {
        if !self.0.contains_key(bucket) {
            let assets = remote::assets_in(REPO, bucket)?;
            self.0.insert(bucket.to_owned(), assets);
        }
        Ok(self.0.get_mut(bucket).expect("just inserted"))
    }

    /// Forget a bucket's listing, so the next question asks GitHub again.
    fn forget(&mut self, bucket: &str) {
        self.0.remove(bucket);
    }

    /// Compares the asset of the copy's name with the bytes it must hold, by GitHub's SHA-256
    /// digest (`expected` is asked only when an asset of that name exists).
    fn held(&mut self, copy: &Copy, expected: impl FnOnce() -> Result<String>) -> Result<Held> {
        let Some(asset) = self
            .listing(&copy.bucket)?
            .as_ref()
            .and_then(|assets| assets.iter().find(|a| a.name == copy.asset))
            .map(|a| (a.size, a.sha256().map(str::to_owned)))
        else {
            return Ok(Held::Absent);
        };
        Ok(match asset {
            (_, None) => Held::Other("GitHub reports no SHA-256 digest for it".to_owned()),
            (size, Some(digest)) => {
                let want = expected()?;
                if digest == want && size == copy.size {
                    Held::Good
                } else {
                    Held::Other(format!("it holds {size} bytes with SHA-256 {digest}, not {} bytes with {want}", copy.size))
                }
            }
        })
    }
}

/// The SHA-256 each copy's asset must have: the entry's for a whole file, the part's bytes in
/// the store for a part of a split file (hashed once, when asked).
struct Digests<'a> {
    root: &'a Path,
    collection: &'a Collection,
    parts: BTreeMap<String, String>,
}

impl<'a> Digests<'a> {
    fn new(root: &'a Path, collection: &'a Collection) -> Self {
        Digests { root, collection, parts: BTreeMap::new() }
    }

    fn of(&mut self, copy: &Copy) -> Result<String> {
        let entry = &self.collection.entries[copy.entry];
        let Some(index) = copy.part else { return Ok(entry.sha256.clone()) };
        if let Some(sha) = self.parts.get(&copy.url) {
            return Ok(sha.clone());
        }
        let store = store_path(self.root, entry);
        let mut file = fs::File::open(&store).with_context(|| {
            format!("{}: checking the part {} needs the store file {}", entry.label(), copy.asset, store.display())
        })?;
        file.seek(SeekFrom::Start(index * PART_BYTES))?;
        let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
        let mut reader = file.take(copy.size);
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sha2::Digest::update(&mut hasher, &buf[..n]);
        }
        let sha: String = sha2::Digest::finalize(hasher).iter().map(|b| format!("{b:02x}")).collect();
        self.parts.insert(copy.url.clone(), sha.clone());
        Ok(sha)
    }
}

/// Every copy whose bucket does not hold its bytes under its name, with what is there.
fn lacking(collection: &Collection, buckets: &mut Buckets, digests: &mut Digests) -> Result<Vec<(Copy, Held)>> {
    let all = copies(collection)?;
    let names: BTreeSet<&str> = all.iter().map(|c| c.bucket.as_str()).collect();
    eprintln!("[info] asking {REPO} for the assets of {} bucket(s): {}", names.len(), names.into_iter().collect::<Vec<_>>().join(", "));
    let mut out = Vec::new();
    for copy in all {
        match buckets.held(&copy, || digests.of(&copy))? {
            Held::Good => {}
            held => out.push((copy, held)),
        }
    }
    Ok(out)
}

/// The current `index.tsv` of `LevitateOS/sources` (through the API, not the CDN); empty when
/// the repository or the file does not exist yet.
fn current_index() -> Result<Index> {
    match remote::repo_file_in(REPO, "index.tsv")? {
        Some(bytes) => parse_index(&String::from_utf8_lossy(&bytes)),
        None => parse_index(""),
    }
}

/// Why a copy may not be uploaded over what its bucket holds, when `index.tsv` lists that URL:
/// a listed asset is never replaced.
fn indexed_conflict(index: &Index, copy: &Copy, entry: &Entry, why: &str) -> Option<String> {
    let (sha, _) = index.by_url.get(&copy.url)?;
    Some(if *sha != entry.sha256 {
        format!(
            "{} is listed in index.tsv for SHA-256 {sha}, but this collection planned {} under that name; SOURCES.txt \
             was planned against an older index.tsv. Collect again: the build then plans the next free name \
             ({}.2, .3 ...)",
            copy.url, entry.sha256, copy.asset
        )
    } else {
        format!(
            "{} is listed in index.tsv for this SHA-256, but {why}. A listed asset is never replaced. Download it \
             (gh release download {} -R {REPO} -p {}) and compare its SHA-256 with index.tsv; when it differs, say so in \
             an issue: the copy is damaged, and a release must name another copy",
            copy.url, copy.bucket, copy.asset
        )
    })
}

/// A failure, named by the source it belongs to.
type Failure = (String, String);

fn store_path(root: &Path, entry: &Entry) -> PathBuf {
    if entry.store.is_empty() { root.join(STORE).join(&entry.sha256) } else { root.join(&entry.store) }
}

/// The store file of `entry`, checked by size and SHA-256.
fn checked_store_file(root: &Path, entry: &Entry) -> Result<PathBuf> {
    let path = store_path(root, entry);
    let meta = fs::metadata(&path).map_err(|_| {
        anyhow::anyhow!(
            "{} is not in the store ({}); collect it again with the build, or add the file by hand: cargo xtask \
             release sources --add FILE",
            entry.label(),
            path.display()
        )
    })?;
    ensure!(
        meta.len() == entry.size,
        "{}: {} has {} bytes, sources.json says {}; collect it again with the build",
        entry.label(),
        path.display(),
        meta.len(),
        entry.size
    );
    let sha = super::sha256_file(&path)?;
    ensure!(
        sha == entry.sha256,
        "{}: {} holds SHA-256 {sha}, sources.json says {}; delete it and collect it again with the build",
        entry.label(),
        path.display(),
        entry.sha256
    );
    Ok(path)
}

/// Put the bytes of `copy` at `<staging>/<bucket>/<asset>` (a hard link of the store file, or
/// the part's bytes).
fn stage(store: &Path, copy: &Copy, staging: &Path) -> Result<PathBuf> {
    let dir = staging.join(&copy.bucket);
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let target = dir.join(&copy.asset);
    let _ = fs::remove_file(&target);
    match copy.part {
        None => {
            if fs::hard_link(store, &target).is_err() {
                fs::copy(store, &target).with_context(|| format!("copying {} to {}", store.display(), target.display()))?;
            }
        }
        Some(index) => {
            let mut from = fs::File::open(store).with_context(|| format!("opening {}", store.display()))?;
            from.seek(SeekFrom::Start(index * PART_BYTES))?;
            let mut to = fs::File::create(&target).with_context(|| format!("creating {}", target.display()))?;
            let written = std::io::copy(&mut from.take(copy.size), &mut to)?;
            ensure!(written == copy.size, "{}: wrote {written} of {} bytes", target.display(), copy.size);
        }
    }
    Ok(target)
}

/// Upload every copy in `todo` to its bucket (creating the bucket release when absent). An
/// asset of the same name is replaced only when `index.tsv` does not list it (a leftover of an
/// interrupted run); a listed one never. Returns the copies that could not be uploaded.
fn upload(
    root: &Path,
    collection: &Collection,
    index: &Index,
    buckets: &mut Buckets,
    todo: &[(Copy, Held)],
) -> Result<Vec<Failure>> {
    let staging = root.join(".artifacts/sources/upload");
    let mut checked: BTreeMap<usize, Result<PathBuf, String>> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut touched = BTreeSet::new();
    for (n, (copy, held)) in todo.iter().enumerate() {
        let entry = &collection.entries[copy.entry];
        if let Some((sha, _)) = index.by_url.get(&copy.url)
            && *sha != entry.sha256
        {
            failures.push((entry.label(), indexed_conflict(index, copy, entry, "").unwrap_or_default()));
            continue;
        }
        let replace = match held {
            Held::Absent => false,
            Held::Good => continue,
            Held::Other(why) => {
                if let Some(reason) = indexed_conflict(index, copy, entry, why) {
                    failures.push((entry.label(), reason));
                    continue;
                }
                eprintln!("[info] {} in {}: {why}; index.tsv does not list it, so it is replaced", copy.asset, copy.bucket);
                true
            }
        };
        let store = checked
            .entry(copy.entry)
            .or_insert_with(|| checked_store_file(root, entry).map_err(|e| format!("{e:#}")))
            .clone();
        let store = match store {
            Ok(path) => path,
            Err(reason) => {
                failures.push((entry.label(), reason));
                continue;
            }
        };
        let result = (|| -> Result<()> {
            let listing = buckets.listing(&copy.bucket)?;
            if listing.is_none() {
                remote::create_release_in(
                    REPO,
                    &copy.bucket,
                    "Source files of LevitateOS and AcornOS releases, one asset per source package, named by world, \
                     name and version. index.tsv in this repository gives each file's SHA-256, size and bucket. \
                     Written by `cargo xtask release sources`. A bucket is never deleted.",
                )?;
                *listing = Some(Vec::new());
            }
            let assets = listing.as_mut().expect("set above");
            ensure!(
                replace || assets.len() < BUCKET_LIMIT,
                "{} already holds {} assets, GitHub's limit; the build plans the next bucket (-2, -3 ...) once one \
                 holds 900, so collect again",
                copy.bucket,
                assets.len()
            );
            let staged = stage(&store, copy, &staging)?;
            eprintln!("[info] ({}/{}) uploading {} ({} bytes) to {}", n + 1, todo.len(), copy.asset, copy.size, copy.bucket);
            let sent = if replace {
                remote::upload_in(REPO, &copy.bucket, &staged)
            } else {
                remote::upload_new_in(REPO, &copy.bucket, &staged)
            };
            let _ = fs::remove_file(&staged);
            sent
        })();
        touched.insert(copy.bucket.clone());
        if let Err(error) = result {
            failures.push((entry.label(), format!("uploading {}: {error:#}", copy.url)));
        }
    }
    // What was uploaded is checked by GitHub's digest before it goes into index.tsv.
    for bucket in touched {
        buckets.forget(&bucket);
    }
    Ok(failures)
}

// ---------------------------------------------------------------- index.tsv

/// URL -> (SHA-256, size) of every asset `index.tsv` lists, and the (SHA-256, bucket) pairs.
struct Index {
    by_url: BTreeMap<String, (String, u64)>,
    pairs: BTreeSet<(String, String)>,
}

fn parse_index(text: &str) -> Result<Index> {
    let mut index = Index { by_url: BTreeMap::new(), pairs: BTreeSet::new() };
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        ensure!(fields.len() == 5, "index.tsv: not a line of 5 tab-separated fields: {line}");
        let (sha, bucket) = (fields[0].to_owned(), fields[3]);
        let size: u64 = fields[1].parse().with_context(|| format!("index.tsv: size {:?} is not a number", fields[1]))?;
        let assets: Vec<&str> = fields[2].split(',').collect();
        for (k, asset) in assets.iter().enumerate() {
            let part = if assets.len() > 1 { part_size(size, k as u64) } else { size };
            index.by_url.insert(format!("{ASSET_BASE}/{bucket}/{asset}"), (sha.clone(), part));
        }
        index.pairs.insert((sha, bucket.to_owned()));
    }
    Ok(index)
}

/// The `index.tsv` lines of the entries whose every copy is now in its bucket.
fn index_lines(
    collection: &Collection,
    buckets: &mut Buckets,
    digests: &mut Digests,
) -> Result<Vec<(String, String, String)>> {
    let mut by_entry: BTreeMap<usize, Vec<Copy>> = BTreeMap::new();
    for copy in copies(collection)? {
        by_entry.entry(copy.entry).or_default().push(copy);
    }
    let mut lines = Vec::new();
    for (index, list) in by_entry {
        let entry = &collection.entries[index];
        let bucket = &list[0].bucket;
        ensure!(
            list.iter().all(|c| &c.bucket == bucket),
            "sources.json: the parts of {} name more than one bucket",
            entry.label()
        );
        let mut all_there = true;
        for copy in &list {
            all_there &= matches!(buckets.held(copy, || digests.of(copy))?, Held::Good);
        }
        if all_there {
            let assets: Vec<&str> = list.iter().map(|c| c.asset.as_str()).collect();
            let line = format!("{}\t{}\t{}\t{bucket}\t{}", entry.sha256, entry.size, assets.join(","), collection.label());
            lines.push((entry.sha256.clone(), bucket.clone(), line));
        }
    }
    Ok(lines)
}

/// Append the lines `index.tsv` lacks, commit and push them to `LevitateOS/sources`, and
/// refresh the local copy. Returns how many lines were added.
fn push_index(root: &Path, lines: &[(String, String, String)], label: &str) -> Result<usize> {
    let clone = remote::clone_repo(REPO).with_context(|| {
        format!(
            "cloning {REPO}; when it does not exist yet, create it public and push docs/sources-repo/ of this \
             checkout as its first commit"
        )
    })?;
    let path = clone.dir.join("index.tsv");
    let mut text = fs::read_to_string(&path).unwrap_or_default();
    if text.trim().is_empty() {
        text = format!("{INDEX_HEADER}\n");
    }
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let known = parse_index(&text)?.pairs;
    let mut added = 0;
    for (sha, bucket, line) in lines {
        if !known.contains(&(sha.clone(), bucket.clone())) {
            text.push_str(line);
            text.push('\n');
            added += 1;
        }
    }
    if added > 0 {
        fs::write(&path, &text)?;
        clone.commit_and_push(&["index.tsv"], &format!("index.tsv: {added} copies for {label}"))?;
    }
    let local = root.join(LOCAL_INDEX);
    if let Some(dir) = local.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&local, &text).with_context(|| format!("writing {}", local.display()))?;
    Ok(added)
}

// ---------------------------------------------------------------- HEAD checks

/// One URL to check and the size it must have.
struct Probe {
    label: String,
    url: String,
    size: u64,
}

fn probes(collection: &Collection) -> Result<Vec<Probe>> {
    Ok(copies(collection)?
        .into_iter()
        .map(|c| Probe { label: collection.entries[c.entry].label(), url: c.url, size: c.size })
        .collect())
}

/// The final HTTP status and Content-Length of a HEAD request, redirects followed.
fn head(url: &str) -> Result<(u16, Option<u64>)> {
    let out = Command::new("curl")
        .args(["-sSIL", "--max-time", "60", "--retry", "2"])
        .arg(url)
        .output()
        .context("running curl (install curl)")?;
    ensure!(out.status.success(), "curl failed ({}): {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
    let mut status = None;
    let mut length = None;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let line = line.trim();
        if line.starts_with("HTTP/") {
            status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok());
            length = None;
        } else if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().ok();
        }
    }
    Ok((status.context("curl printed no HTTP status")?, length))
}

/// HEAD every probe (16 at a time); the ones that do not answer 200 with their size.
fn check_urls(probes: &[Probe]) -> Vec<Failure> {
    eprintln!("[info] HEAD-checking {} mirror URLs", probes.len());
    let answers = crate::tasks::mirror::parallel(probes, |p| head(&p.url));
    let mut failures = Vec::new();
    for (probe, answer) in probes.iter().zip(answers) {
        let reason = match answer {
            Ok((200, Some(size))) if size == probe.size => continue,
            Ok((200, Some(size))) => format!("{} has {size} bytes, not {}", probe.url, probe.size),
            Ok((200, None)) => format!("{} gave no size", probe.url),
            Ok((code, _)) => format!("{} answered HTTP {code}", probe.url),
            Err(error) => format!("{}: {error:#}", probe.url),
        };
        failures.push((probe.label.clone(), reason));
    }
    failures
}

/// Print the failures (at most 20) and say how many sources they are.
fn report(failures: &[Failure]) -> (usize, String) {
    let sources: BTreeSet<&str> = failures.iter().map(|(l, _)| l.as_str()).collect();
    for (label, reason) in failures.iter().take(20) {
        eprintln!("  [not mirrored] {label}: {reason}");
    }
    if failures.len() > 20 {
        eprintln!("  ... and {} more", failures.len() - 20);
    }
    let names: Vec<&str> = sources.iter().copied().take(5).collect();
    let more = if sources.len() > 5 { format!(" and {} more", sources.len() - 5) } else { String::new() };
    (sources.len(), format!("{}{more}", names.join(", ")))
}

/// Upload what the buckets lack, add the index lines, HEAD-check every URL. Returns the failures.
fn mirror(root: &Path, collection: &Collection, buckets: &mut Buckets) -> Result<Vec<Failure>> {
    let index = current_index()?;
    let mut digests = Digests::new(root, collection);
    let todo = lacking(collection, buckets, &mut digests)?;
    eprintln!("[info] {} of the collection's assets are not in their buckets yet", todo.len());
    let mut failures = upload(root, collection, &index, buckets, &todo)?;
    let lines = index_lines(collection, buckets, &mut digests)?;
    let added = push_index(root, &lines, &collection.label())?;
    eprintln!("[info] index.tsv: {added} new line(s) pushed to {REPO}");
    failures.extend(check_urls(&probes(collection)?));
    Ok(failures)
}

// ---------------------------------------------------------------- release sources

pub fn run(args: &[String]) -> Result<()> {
    let (positional, options) =
        parse(args, &["--dir", "--add", "--backfill", "--commit", "--token", "--signer"], &["--plan"])?;
    let root = crate::util::repo::repo_root()?;
    if let Some(file) = option(&options, "--add") {
        ensure!(positional.len() <= 1, "{}", super::USAGE);
        return add(&root, Path::new(file));
    }
    ensure!(positional.len() == 1, "{}", super::USAGE);
    let distro = positional[0].clone();
    os_of(&distro)?;
    if flag(&options, "--plan") {
        return crate::util::distro_builder::run(&root, &distro_builder::cli::Command::SourcesPlan { distro });
    }
    if let Some(serial) = option(&options, "--backfill") {
        let serial: u64 = serial.parse().with_context(|| format!("--backfill {serial}: give a published serial number"))?;
        return backfill(&root, &distro, serial, &options);
    }
    let dir = match option(&options, "--dir") {
        Some(d) => PathBuf::from(d),
        None => super::newest_release_dir(&root, &distro)?,
    };
    let collection = Collection::read(&dir.join(SOURCES_JSON))?;
    ensure!(collection.os == os_of(&distro)?, "{} is for {}, not {distro}", dir.join(SOURCES_JSON).display(), collection.os);
    let gaps = collection.incomplete();
    if !gaps.is_empty() {
        for line in &gaps {
            eprintln!("  [missing] {line}");
        }
        bail!(
            "{} says the collection is not complete ({} line(s) above); build the release again without --no-sources, \
             or fix the listed entries and build again. Nothing was uploaded",
            dir.join(SOURCES_JSON).display(),
            gaps.len()
        );
    }
    step("token", super::signer::use_publish_token(&options, None));
    let failures = mirror(&root, &collection, &mut Buckets::default())?;
    if !failures.is_empty() {
        let (count, names) = report(&failures);
        bail!(
            "SOURCES.txt names {count} sources that are not mirrored: {names}. Run cargo xtask release sources {distro} \
             again (it resumes), after fixing what the lines above name"
        );
    }
    println!(
        "every mirror URL of {} ({} sources) answers 200 with its size",
        collection.label(),
        collection.entries.len()
    );
    Ok(())
}

/// `--add FILE`: copy a file into the builder store under its SHA-256.
fn add(root: &Path, file: &Path) -> Result<()> {
    ensure!(file.is_file(), "{} is not a file", file.display());
    let sha = super::sha256_file(file)?;
    let store = root.join(STORE);
    fs::create_dir_all(&store).with_context(|| format!("creating {}", store.display()))?;
    let target = store.join(&sha);
    if target.is_file() && super::sha256_file(&target)? == sha {
        eprintln!("[info] {} is already in the store", file.display());
    } else {
        let partial = store.join(format!(".{sha}.partial"));
        fs::copy(file, &partial).with_context(|| format!("copying {} into {}", file.display(), store.display()))?;
        fs::rename(&partial, &target)?;
        eprintln!("[info] stored {} as {}", file.display(), target.display());
    }
    println!("{sha}");
    Ok(())
}

/// `--backfill SERIAL`: mirror the source of an old published release, whose `SOURCES.txt`
/// has no mirror column, and add `SOURCES-MIRROR.txt` and the third-party notice of its tools
/// to its GitHub release. Both read a detached worktree of the release's source commit
/// (`source.commit` of its release.json, else `--commit`), made first and removed at the end.
fn backfill(root: &Path, distro: &str, serial: u64, options: &super::Options) -> Result<()> {
    use install_tests::release_cache::{self, Want};
    let os = os_of(distro)?;
    let tag = format!("{os}-{serial}");
    let published = step(
        "download",
        (|| {
            let published = release_cache::fetch(root, os, serial, Want { install: false, base: true })?;
            let member = &published.manifest["sources"];
            let url = member["url"].as_str().with_context(|| format!("the manifest of {tag} names no SOURCES.txt"))?;
            let want = member["sha256"].as_str().context("the manifest's sources has no sha256")?;
            let list = published.dir.join(super::SOURCES);
            if !(list.is_file() && super::sha256_file(&list)? == want) {
                let bytes = remote::fetch_url(url)?.with_context(|| format!("{url} answered 404"))?;
                fs::write(&list, bytes)?;
                let got = super::sha256_file(&list)?;
                ensure!(got == want, "{url} has SHA-256 {got}; the signed manifest of {tag} says {want}");
            }
            Ok(published)
        })(),
    );
    let commit = step(
        "commit",
        (|| {
            let recorded = published.manifest["source"]["commit"].as_str().filter(|c| !c.is_empty());
            let given = option(options, "--commit").filter(|c| !c.is_empty());
            if let Some(g) = given {
                ensure!(
                    g.len() >= 7 && g.bytes().all(|b| b.is_ascii_hexdigit()),
                    "--commit {g} is not a commit: give at least 7 hex digits of the superproject commit {tag} was \
                     built from (docs/release-runbook.md, \"The source store: one-time steps\")"
                );
            }
            match (recorded, given) {
                (Some(r), Some(g)) => {
                    ensure!(
                        r.starts_with(g) || g.starts_with(r),
                        "--commit {g} differs from {r}, the source.commit of {tag}'s signed release.json; drop --commit"
                    );
                    Ok(r.to_owned())
                }
                (Some(r), None) => Ok(r.to_owned()),
                (None, Some(g)) => Ok(g.to_owned()),
                (None, None) => bail!(
                    "{tag}'s release.json records no source.commit (it predates the source block); pass --commit COMMIT, \
                     the superproject commit {tag} was built from (docs/release-engineering.md, \"The source store: \
                     one-time steps\")"
                ),
            }
        })(),
    );
    let list = published.dir.join(super::SOURCES);
    let base = published.file("base")?;
    let output = root.join(".artifacts/sources").join(distro).join(format!("backfill-{serial}"));
    let worktree = step(
        "worktree",
        Worktree::add(root, &root.join(".artifacts/sources").join(distro).join(format!("backfill-{serial}-tree")), &commit),
    );
    // The worktree is removed whatever happens below: the steps report through `result`.
    let result = backfill_steps(root, distro, serial, &tag, &commit, &worktree.dir, &list, &base, &output, options);
    drop(worktree);
    result
}

/// Print `[ok] name`, or give the error with the step's name (the caller prints it).
fn soft_step<T>(name: &str, result: Result<T>) -> Result<T> {
    match result {
        Ok(value) => {
            eprintln!("[ok] {name}");
            Ok(value)
        }
        Err(error) => Err(error.context(format!("step {name}"))),
    }
}

#[allow(clippy::too_many_arguments)]
fn backfill_steps(
    root: &Path,
    distro: &str,
    serial: u64,
    tag: &str,
    commit: &str,
    tree: &Path,
    list: &Path,
    base: &Path,
    output: &Path,
    options: &super::Options,
) -> Result<()> {
    let os = os_of(distro)?;
    soft_step(
        "collect",
        crate::util::distro_builder::run(
            root,
            &distro_builder::cli::Command::SourcesBackfill {
                distro: distro.to_owned(),
                serial,
                list: list.to_owned(),
                base: base.to_owned(),
                tree: tree.to_owned(),
                output: output.to_owned(),
            },
        ),
    )?;
    let collection = Collection::read(&output.join(SOURCES_JSON))?;
    ensure!(
        collection.os == os && collection.serial == serial,
        "{} is for {}, not {tag}",
        output.join(SOURCES_JSON).display(),
        collection.label()
    );
    let mirror_list = output.join(MIRROR_LIST);
    ensure!(mirror_list.is_file(), "the backfill wrote no {}", mirror_list.display());
    let gaps = collection.incomplete();
    if !gaps.is_empty() {
        for line in &gaps {
            eprintln!("  [missing] {line}");
        }
        bail!(
            "the backfill of {tag} could not collect {} source(s), listed above; fix them (add a file by hand with \
             --add FILE) and run the backfill again. Nothing was uploaded",
            gaps.len()
        );
    }
    let notice = output.join(NOTICE);
    soft_step("notice", old_tools_notice(root, tag, commit, tree, &notice))?;
    soft_step("token", super::signer::use_publish_token(options, None))?;
    let failures = soft_step("sources", mirror(root, &collection, &mut Buckets::default()))?;
    if !failures.is_empty() {
        let (count, names) = report(&failures);
        bail!(
            "{MIRROR_LIST} names {count} sources that are not mirrored: {names}. Run cargo xtask release sources \
             {distro} --backfill {serial} again (it resumes), after fixing what the lines above name"
        );
    }
    soft_step("unsigned assets", (|| {
        let assets = remote::assets(tag)?.with_context(|| format!("{} has no release {tag}", remote::REPO))?;
        for file in [&mirror_list, &notice] {
            let name = file.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            ensure!(name == MIRROR_LIST || name == NOTICE, "backfill adds only {MIRROR_LIST} and {NOTICE}, not {name}");
            let sha = super::sha256_file(file)?;
            if assets.iter().any(|a| a.name == name && a.sha256() == Some(sha.as_str())) {
                eprintln!("[info] {tag} already carries this {name}");
            } else {
                eprintln!("[info] adding {name} to {tag} (unsigned; release.json, its .sig and SOURCES.txt stay as they are)");
                remote::upload(tag, file)?;
            }
        }
        Ok(())
    })())?;
    soft_step(
        "release notes",
        (|| {
            let mut body = remote::release_body(remote::REPO, tag)?.trim_end().to_owned();
            let download = format!("https://github.com/{}/releases/download/{tag}", remote::REPO);
            let mut changed = false;
            if !body.contains(MIRROR_LIST) {
                body.push_str(&format!(
                    "\n\n{MIRROR_BODY_PREFIX} [{MIRROR_LIST}]({download}/{MIRROR_LIST}) lists a copy of every source \
                     in SOURCES.txt, with its SHA-256, in https://github.com/{REPO}. The build config of the busybox \
                     binary in this release's initramfs (busybox.net's prebuilt 1.35.0) is not held; its 1.35.0 source \
                     tarball is mirrored."
                ));
                changed = true;
            }
            if !body.contains(NOTICE) {
                body.push_str(&format!(
                    "\n\n{NOTICE_BODY_PREFIX} [{NOTICE}]({download}/{NOTICE}) holds the licences of the crates, \
                     Rust's standard library and musl linked into this release's tools and Ginux, generated from the \
                     source commit {commit} after the release."
                ));
                changed = true;
            }
            if changed {
                remote::set_release_body(remote::REPO, tag, &format!("{body}\n"))
            } else {
                eprintln!("[info] the notes of {tag} already point at {MIRROR_LIST} and {NOTICE}");
                Ok(())
            }
        })(),
    )?;
    println!(
        "backfilled {tag}: {} sources mirrored, {MIRROR_LIST} and {NOTICE} added to the release",
        collection.entries.len()
    );
    Ok(())
}

/// The third-party notice of an old release's tools: every tool package the build ships
/// (`distro_builder::recipe::tools::tool_packages`) that the release's own tree (the worktree
/// `tree` of `commit`) has, plus Ginux. The crate graphs come from that tree; the standard
/// licence texts and musl's COPYRIGHT from this checkout's `LICENSES/`.
fn old_tools_notice(root: &Path, tag: &str, commit: &str, tree: &Path, out: &Path) -> Result<()> {
    use distro_builder::notices;
    let members = workspace_packages(tree)?;
    let mut packages = Vec::new();
    for package in distro_builder::recipe::tools::tool_packages() {
        if members.contains(package) {
            packages.push(package);
        } else {
            eprintln!("[info] {package} is not a package of {tag}'s tree; it has no entry");
        }
    }
    ensure!(!packages.is_empty(), "{tag}'s tree at {commit} has none of the tool packages");
    let rust = notices::pinned_rust_version(tree)?;
    eprintln!("[info] {tag}: tools {} with Rust {rust}", packages.join(", "));
    let mut notice = notices::Notice::new(format!("{tag} tools ({}) and Ginux", packages.join(", ")));
    notice.note(format!(
        "Generated after the release from its source commit {commit}, for systems that run its tools (recab on A/B \
         systems is never updated). LevitateOS's own crates are under LICENSE-MIT and LICENSE-APACHE; Ginux is \
         Apache-2.0 with its NOTICE (https://github.com/LevitateOS/ginux)."
    ));
    notice.add_workspace(root, &tree.join("Cargo.toml"), None, &packages)?;
    notice.add_rust_std_version(root, &rust)?;
    notice.add_musl_for(root, &rust)?;
    notice.merge(notices::ginux_of(root, tree)?);
    fs::write(out, notice.render()).with_context(|| format!("writing {}", out.display()))?;
    eprintln!("[info] wrote {}", out.display());
    Ok(())
}

/// The package names of the Cargo workspace at `dir`.
fn workspace_packages(dir: &Path) -> Result<BTreeSet<String>> {
    let out = Command::new("cargo")
        .args(["metadata", "--offline", "--no-deps", "--format-version", "1", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .current_dir(dir)
        .output()
        .context("running cargo metadata")?;
    ensure!(
        out.status.success(),
        "cargo metadata of {} failed (the crates must be in cargo's cache; a build of that tree fills it): {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).context("parsing cargo metadata")?;
    Ok(value["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["name"].as_str().map(str::to_owned))
        .collect())
}

/// A detached worktree of a commit, with its submodules at that commit's pins (all but the
/// website and the docs content; the builder's backfill reads distro/builder, tools/recipe and
/// recipes). Dropping it removes the folder and prunes the worktree record (`git worktree remove` refuses a tree with submodules).
struct Worktree {
    root: PathBuf,
    dir: PathBuf,
}

impl Worktree {
    fn add(root: &Path, dir: &Path, commit: &str) -> Result<Self> {
        let git = |cwd: &Path, args: &[&str]| -> Result<()> {
            let status = Command::new("git").arg("-C").arg(cwd).args(args).status().context("running git")?;
            ensure!(status.success(), "git {} failed ({status})", args.join(" "));
            Ok(())
        };
        if dir.exists() {
            fs::remove_dir_all(dir).with_context(|| format!("removing the old {}", dir.display()))?;
        }
        git(root, &["worktree", "prune"])?;
        git(root, &["worktree", "add", "--detach", &dir.to_string_lossy(), commit])
            .with_context(|| format!("checking out {commit} (fetch it first when this checkout lacks it)"))?;
        let worktree = Worktree { root: root.to_owned(), dir: dir.to_owned() };
        let listed = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["config", "-f", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"])
            .output()
            .context("running git")?;
        let paths: Vec<String> = String::from_utf8_lossy(&listed.stdout)
            .lines()
            .filter_map(|l| l.split_once(' ').map(|(_, p)| p.to_owned()))
            .filter(|p| !matches!(p.as_str(), "docs/website" | "docs/content"))
            .collect();
        for path in &paths {
            // Objects come from this checkout's copy of the submodule where it has them.
            let reference = root.join(path);
            let mut args = vec!["submodule", "update", "--init", "--recursive"];
            let reference_text = reference.to_string_lossy().into_owned();
            if reference.join(".git").exists() {
                args.extend(["--reference", reference_text.as_str()]);
            }
            args.extend(["--", path.as_str()]);
            git(dir, &args).with_context(|| format!("checking out the submodule {path} at {commit}'s pin"))?;
        }
        Ok(worktree)
    }
}

impl Drop for Worktree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        let _ = Command::new("git").arg("-C").arg(&self.root).args(["worktree", "prune"]).status();
    }
}

// ---------------------------------------------------------------- release sources-check

/// A data row of a source list: its label, SHA-256 and mirror URLs.
struct Row {
    label: String,
    sha: String,
    urls: Vec<String>,
}

/// The rows of a source list and whether it has the mirror column (7 columns; the 1.0 lists
/// have 6 and no mirror column).
fn rows(text: &str) -> (bool, Vec<Row>) {
    let mut mirrored = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() == 7 {
            mirrored = true;
            out.push(Row {
                label: format!("{} {}", fields[0], fields[1]),
                sha: fields[4].to_owned(),
                urls: fields[5].split(',').map(str::trim).filter(|u| u.starts_with("https://")).map(str::to_owned).collect(),
            });
        }
    }
    (mirrored, out)
}

/// `release sources-check <os> <serial>`: HEAD-check every mirror URL a published release's
/// `SOURCES.txt` (and `SOURCES-MIRROR.txt`) names, sizes from `index.tsv`.
pub fn check(args: &[String]) -> Result<()> {
    let (positional, _) = parse(args, &[], &[])?;
    ensure!(positional.len() == 2, "{}", super::USAGE);
    let os = positional[0].as_str();
    let distro = distro_of(os)?;
    let serial: u64 = positional[1].parse().with_context(|| format!("{}: give a published serial number", positional[1]))?;
    let tag = format!("{os}-{serial}");
    let base = format!("https://github.com/{}/releases/download/{tag}", remote::REPO);
    let list = remote::fetch_url(&format!("{base}/{}", super::SOURCES))?
        .with_context(|| format!("{tag} has no {} asset", super::SOURCES))?;
    let extra = remote::fetch_url(&format!("{base}/{MIRROR_LIST}"))?;
    let (mirrored, mut all) = rows(&String::from_utf8_lossy(&list));
    let mut lists = Vec::new();
    if mirrored {
        lists.push(super::SOURCES);
    } else {
        all.clear();
    }
    if let Some(extra) = &extra {
        let (_, more) = rows(&String::from_utf8_lossy(extra));
        all.extend(more);
        lists.push(MIRROR_LIST);
    }
    ensure!(
        !lists.is_empty(),
        "{tag}'s SOURCES.txt has no mirror column and the release has no {MIRROR_LIST}; mirror its source with \
         cargo xtask release sources {distro} --backfill {serial}"
    );
    ensure!(!all.is_empty(), "{tag}'s {} list(s) hold no source rows", lists.join(" and "));
    let index = match remote::fetch_url(INDEX_RAW)? {
        Some(bytes) => parse_index(&String::from_utf8_lossy(&bytes))?,
        None => bail!("{INDEX_RAW} answered 404; {REPO} has no index.tsv, so nothing is mirrored"),
    };
    let mut failures: Vec<Failure> = Vec::new();
    let mut probes = Vec::new();
    for row in &all {
        if row.urls.is_empty() {
            failures.push((row.label.clone(), "the list names no mirror URL".to_owned()));
        }
        for url in &row.urls {
            match index.by_url.get(url) {
                None => failures.push((row.label.clone(), format!("{url} is not in index.tsv"))),
                Some((sha, _)) if *sha != row.sha => failures.push((
                    row.label.clone(),
                    format!("index.tsv gives {url} the SHA-256 {sha}; the list says {}", row.sha),
                )),
                Some((_, size)) => probes.push(Probe { label: row.label.clone(), url: url.clone(), size: *size }),
            }
        }
    }
    failures.extend(check_urls(&probes));
    if !failures.is_empty() {
        let (count, names) = report(&failures);
        bail!(
            "{tag}: {} name(s) {count} sources that are not mirrored: {names}. Upload them with cargo xtask release \
             sources {distro}{}",
            lists.join(" and "),
            if mirrored { String::new() } else { format!(" --backfill {serial}") }
        );
    }
    println!("{tag}: {} ({} rows, {} URLs) all answer 200 with their size", lists.join(" and "), all.len(), probes.len());
    Ok(())
}

// ---------------------------------------------------------------- release publish

/// The source gate of `release publish` (D6): what the first step found, for the upload step
/// after the token and the check before the channel.
pub struct Gate {
    distro: String,
    collection: Option<Collection>,
    /// The mirror URLs SOURCES.txt names, with the size each must have.
    listed: Vec<Probe>,
    todo: usize,
    gap: Option<String>,
}

impl Gate {
    /// Refuse, or with `--promote-without-sources` warn and go on.
    fn refuse(&self, message: String) -> Result<()> {
        match &self.gap {
            Some(reason) => {
                eprintln!("[warn] {message}");
                eprintln!("[warn] going on because of --promote-without-sources {reason:?}");
                Ok(())
            }
            None => bail!("{message}"),
        }
    }

    fn not_mirrored(&self, failures: &[Failure]) -> Result<()> {
        if failures.is_empty() {
            return Ok(());
        }
        let (count, names) = report(failures);
        self.refuse(format!(
            "SOURCES.txt names {count} sources that are not mirrored: {names}. Run cargo xtask release sources {}, \
             or pass --promote-without-sources \"<reason>\"",
            self.distro
        ))
    }

    /// Step `sources` (read-only, also on --dry-run and --prepare): `sources.json` is there and
    /// complete, licences are complete, and every asset its buckets lack is in the store.
    pub fn check(dir: &Path, distro: &str, os: &str, serial: u64, gap: Option<&str>) -> Result<Self> {
        let root = crate::util::repo::repo_root()?;
        let mut gate =
            Gate { distro: distro.to_owned(), collection: None, listed: Vec::new(), todo: 0, gap: gap.map(str::to_owned) };
        let list_path = dir.join(super::SOURCES);
        let list = fs::read_to_string(&list_path).ok();
        if list.is_none() {
            gate.refuse(format!(
                "{} is missing: the release has no source list to publish; build it again, or pass \
                 --promote-without-sources \"<reason>\"",
                list_path.display()
            ))?;
        }
        let path = dir.join(SOURCES_JSON);
        if !path.is_file() {
            gate.refuse(format!(
                "{} is missing: the release was built before source collection; build it again (without \
                 --no-sources), or pass --promote-without-sources \"<reason>\"",
                path.display()
            ))?;
            return Ok(gate);
        }
        let collection = Collection::read(&path)?;
        ensure!(
            collection.os == os && collection.serial == serial,
            "{} is for {}, but release.json is {os}-{serial}; build the release again",
            path.display(),
            collection.label()
        );
        let gaps = collection.incomplete();
        if !gaps.is_empty() {
            for line in &gaps {
                eprintln!("  [missing] {line}");
            }
            gate.refuse(format!(
                "sources.json says the collection is not complete ({} line(s) above); build again without \
                 --no-sources, or fix the listed entries and build again, or pass --promote-without-sources \"<reason>\"",
                gaps.len()
            ))?;
        }
        if !collection.licences_complete {
            for line in &collection.licence_gaps {
                eprintln!("  [no licence file] {line}");
            }
            gate.refuse(format!(
                "sources.json says the licence files are not complete ({} origin(s) above, built with \
                 LEVITATE_LICENCE_GAPS=allow); add paths or none to distro/variants/acorn/licence-files.toml and build \
                 again, or pass --promote-without-sources \"<reason>\"",
                collection.licence_gaps.len()
            ))?;
        }
        // SOURCES.txt (signed through release.json) and sources.json must name the same files.
        let planned = copies(&collection)?;
        if let Some(list) = &list {
            let (mirrored, rows) = rows(list);
            let named: BTreeSet<(String, String)> =
                rows.iter().flat_map(|r| r.urls.iter().map(move |u| (r.sha.clone(), u.clone()))).collect();
            let wanted: BTreeSet<(String, String)> =
                planned.iter().map(|c| (collection.entries[c.entry].sha256.clone(), c.url.clone())).collect();
            ensure!(
                mirrored,
                "{} has no mirror column (the 6-column layout of 1.0); build the release again",
                list_path.display()
            );
            if named != wanted {
                let only_list: Vec<String> = named.difference(&wanted).take(5).map(|(s, u)| format!("{u} ({s})")).collect();
                let only_json: Vec<String> = wanted.difference(&named).take(5).map(|(s, u)| format!("{u} ({s})")).collect();
                bail!(
                    "{} and {} name different files (only in SOURCES.txt: {}; only in sources.json: {}); both are \
                     written by the same build, so build the release again",
                    list_path.display(),
                    path.display(),
                    if only_list.is_empty() { "none".to_owned() } else { only_list.join(", ") },
                    if only_json.is_empty() { "none".to_owned() } else { only_json.join(", ") }
                );
            }
            let sizes: BTreeMap<&str, (u64, String)> = planned
                .iter()
                .map(|c| (c.url.as_str(), (c.size, collection.entries[c.entry].label())))
                .collect();
            for row in &rows {
                for url in &row.urls {
                    let (size, label) = sizes[url.as_str()].clone();
                    gate.listed.push(Probe { label, url: url.clone(), size });
                }
            }
        }
        let index = current_index()?;
        let todo = lacking(&collection, &mut Buckets::default(), &mut Digests::new(&root, &collection))?;
        let mut unstorable = Vec::new();
        let mut seen = BTreeSet::new();
        for (copy, held) in &todo {
            let entry = &collection.entries[copy.entry];
            if let Held::Other(why) = held
                && let Some(reason) = indexed_conflict(&index, copy, entry, why)
            {
                unstorable.push((entry.label(), reason));
                continue;
            }
            if let Some((sha, _)) = index.by_url.get(&copy.url)
                && *sha != entry.sha256
            {
                unstorable.push((entry.label(), indexed_conflict(&index, copy, entry, "").unwrap_or_default()));
                continue;
            }
            if seen.insert(copy.entry) {
                let store = store_path(&root, entry);
                if fs::metadata(&store).map(|m| m.len()).ok() != Some(entry.size) {
                    unstorable.push((entry.label(), format!("{} is not in its bucket and not in the store ({})", copy.url, store.display())));
                }
            }
        }
        gate.not_mirrored(&unstorable)?;
        eprintln!(
            "[info] {} sources; {} asset(s) are not in their buckets yet and are uploaded from the store after signing",
            collection.entries.len(),
            todo.len()
        );
        gate.todo = todo.len();
        gate.collection = Some(collection);
        Ok(gate)
    }

    /// What `--dry-run` says the source steps would do.
    pub fn dry_run_lines(&self) -> Vec<String> {
        match &self.collection {
            None => vec!["  upload no source (there is no sources.json)".to_owned()],
            Some(c) => vec![
                format!("  upload {} asset(s) to the buckets of {REPO} and add their index.tsv lines", self.todo),
                format!("  HEAD-check the {} sources' mirror URLs, before the upload of the release and again before the channel", c.entries.len()),
            ],
        }
    }

    /// Step `sources upload` (after the token): upload, index, HEAD-check.
    pub fn upload(&self) -> Result<()> {
        let Some(collection) = &self.collection else { return Ok(()) };
        let root = crate::util::repo::repo_root()?;
        let failures = mirror(&root, collection, &mut Buckets::default())?;
        self.not_mirrored(&failures)
    }

    /// Step `sources check` (before the channel): every mirror URL SOURCES.txt names answers 200
    /// with its size.
    pub fn recheck(&self) -> Result<()> {
        if self.listed.is_empty() {
            return Ok(());
        }
        self.not_mirrored(&check_urls(&self.listed))
    }

    /// The line `--promote-without-sources` puts into the GitHub release body.
    pub fn body_line(reason: &str) -> String {
        format!("{BODY_PREFIX} this release was promoted without its complete source mirrored or licence files complete. Reason: {reason}")
    }
}
