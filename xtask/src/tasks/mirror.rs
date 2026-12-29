//! `cargo xtask mirror check|sync|fetch`: keep the LevitateOS mirror complete.
//!
//! The mirror is GitHub release assets in `LevitateOS/mirror`: 256 releases
//! `sha256-00` to `sha256-ff`, one asset per pinned file, named by its SHA-256
//! (`https://github.com/LevitateOS/mirror/releases/download/sha256-<hh>/<hex>`).
//! Recipe falls over to it when a pinned URL no longer serves its file
//! (`tools/recipe/src/mirrors.rs`). It holds every file whose digest appears in
//! a builder lock (`distro/builder/os-recipes/sources/*-lock.rhai`), the uutils
//! coreutils and sudo-rs pins (`os-recipes/{uutils-coreutils,sudo-rs}/metadata.rhai`)
//! or a group's pins (`recipes/*.pins`), plus the `url` SOURCES of the recipes
//! `distro/mirror.toml` allows. Nothing is ever deleted from it.
//!
//! - `check` sends a HEAD for each file (16 at a time) and fails when one is
//!   missing; `--upstream` also asks each pinned URL and reports the ones gone.
//! - `sync` uploads each missing file, taken from the builder store, the
//!   pinned URL or the parts of the published releases, checked by SHA-256.
//! - `fetch --repo PATH` fills a tree's builder store from the mirror, so an
//!   old release builds although its upstream URLs are gone.
//!
//! Design: docs/production-readiness-designs/05-durable-pinned-inputs.md.

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use super::base::{rel, sha256_file};

/// The mirror's repository and the base its files are read from.
pub const REPO: &str = "LevitateOS/mirror";
pub const BASE: &str = "https://github.com/LevitateOS/mirror/releases/download";
/// The repository whose releases carry the published parts.
const RELEASES: &str = "LevitateOS/releases";
/// The pins of the base's Rust core utilities (with the OpenSSL headers EmberOS's
/// are compiled with) and of its sudo, with rows as a lock's. A tree from before they came in lacks them.
const PROGRAM_PINS: [&str; 2] = [
    "distro/builder/os-recipes/uutils-coreutils/metadata.rhai",
    "distro/builder/os-recipes/sudo-rs/metadata.rhai",
];
/// Requests in flight at once.
const PARALLEL: usize = 16;

/// One pinned file: its name (for the lines printed) and the URLs that pin it.
#[derive(Debug, Clone, Default)]
pub struct Pinned {
    pub name: String,
    pub urls: Vec<String>,
}

impl Pinned {
    fn url(&self) -> &str {
        self.urls.first().map_or("-", String::as_str)
    }
}

/// `<base>/sha256-<first two hex digits>/<hex>`.
pub fn object_url(base: &str, hex: &str) -> String {
    format!("{}/sha256-{}/{hex}", base.trim_end_matches('/'), &hex[..2])
}

/// Every file the mirror must hold for the tree at `repo`, by SHA-256. The
/// allow list comes from `repo`'s `distro/mirror.toml`, or this checkout's
/// when the tree predates it.
pub fn collect(repo: &Path) -> Result<BTreeMap<String, Pinned>> {
    let mut files: BTreeMap<String, Pinned> = BTreeMap::new();
    let mut add = |hex: &str, name: &str, url: &str| {
        let entry = files.entry(hex.to_ascii_lowercase()).or_default();
        if entry.name.is_empty() {
            entry.name = name.to_owned();
        }
        if !entry.urls.iter().any(|known| known == url) {
            entry.urls.push(url.to_owned());
        }
    };

    // The builder locks: rows `[name, name-version, URL, SHA256]`, the
    // `apk_tools()` row included.
    let row = Regex::new(r#"\["([^"]*)", "([^"]*)", "(https?://[^"]+)", "([0-9a-fA-F]{64})"\]"#)?;
    let locks = repo.join("distro/builder/os-recipes/sources");
    let mut lock_files = fs::read_dir(&locks)
        .with_context(|| format!("reading {}", locks.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    lock_files.retain(|path| path.to_string_lossy().ends_with("-lock.rhai"));
    lock_files.sort();
    ensure!(!lock_files.is_empty(), "{} holds no *-lock.rhai", locks.display());
    lock_files.extend(PROGRAM_PINS.iter().map(|pin| repo.join(pin)).filter(|path| path.is_file()));
    for path in &lock_files {
        let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        for caps in row.captures_iter(&text) {
            add(&caps[4], &caps[2], &caps[3]);
        }
    }

    // The pins: `NAME SHA256 BYTES VAR URL LICENCE`, every section.
    let recipes = repo.join("recipes");
    let mut pins = fs::read_dir(&recipes)
        .with_context(|| format!("reading {}", recipes.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    pins.retain(|path| path.extension().is_some_and(|ext| ext == "pins"));
    pins.sort();
    for path in &pins {
        let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('[') || line.starts_with("version ") {
                continue;
            }
            let fields: Vec<&str> = line.split(' ').collect();
            ensure!(
                fields.len() >= 5 && fields[1].len() == 64 && fields[1].bytes().all(|b| b.is_ascii_hexdigit()),
                "{}: not a pin line: {line}",
                path.display()
            );
            add(fields[1], fields[0], fields[4]);
        }
    }

    // The allowed recipes' `url` SOURCES.
    let source = Regex::new(r#"url:\s*"(https?://[^"]+)",\s*sha256:\s*"([0-9a-fA-F]{64})""#)?;
    for recipe in allow_list(repo)? {
        let path = recipes.join(format!("{recipe}.rhai"));
        let text = fs::read_to_string(&path).with_context(|| {
            format!("reading {} (named by distro/mirror.toml)", path.display())
        })?;
        let mut found = false;
        for caps in source.captures_iter(&text) {
            let file = caps[1].rsplit('/').next().unwrap_or(&caps[1]).to_owned();
            add(&caps[2], &format!("{recipe}:{file}"), &caps[1]);
            found = true;
        }
        ensure!(
            found,
            "{} has no `url` SOURCES with a sha256, yet distro/mirror.toml allows it; drop it from the list",
            path.display()
        );
    }
    Ok(files)
}

/// The recipes whose `url` SOURCES the mirror holds (`distro/mirror.toml`).
fn allow_list(repo: &Path) -> Result<Vec<String>> {
    let mut path = repo.join("distro/mirror.toml");
    if !path.is_file() {
        path = crate::util::repo::repo_root()?.join("distro/mirror.toml");
    }
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let block = Regex::new(r"(?s)\[sources\].*?allow\s*=\s*\[(.*?)\]")?
        .captures(&text)
        .with_context(|| format!("{} has no [sources] allow = [...]", path.display()))?[1]
        .to_owned();
    let without_comments: String = block
        .lines()
        .map(|line| line.split('#').next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    let names = Regex::new(r#""([A-Za-z0-9_.-]+)""#)?
        .captures_iter(&without_comments)
        .map(|caps| caps[1].to_owned())
        .collect();
    Ok(names)
}

/// Run `work` over `items`, [`PARALLEL`] at a time, keeping their order.
pub(crate) fn parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = Mutex::new(0usize);
    let results: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..PARALLEL.min(items.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let index = {
                        let mut next = next.lock().unwrap();
                        let index = *next;
                        *next += 1;
                        index
                    };
                    let Some(item) = items.get(index) else { break };
                    let result = work(item);
                    results.lock().unwrap()[index] = Some(result);
                }
            });
        }
    });
    results.into_inner().unwrap().into_iter().map(|r| r.expect("every item ran")).collect()
}

/// The HTTP status curl reports for `args` (no body kept).
fn status_of(args: &[&str], url: &str) -> Result<u16> {
    let out = Command::new("curl")
        .args(["-s", "-o", "/dev/null", "--max-time", "60", "--retry", "2", "-w", "%{http_code}"])
        .args(args)
        .arg(url)
        .output()
        .context("running curl (install curl)")?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim().parse().with_context(|| format!("curl gave no HTTP status for {url}"))
}

/// Whether the mirror at `base` holds `hex`: GitHub answers a present asset
/// with a redirect, a plain mirror with 200, a missing one with 404.
fn in_mirror(base: &str, hex: &str) -> Result<bool> {
    let url = object_url(base, hex);
    match status_of(&["-I"], &url)? {
        200 | 301 | 302 | 303 | 307 | 308 => Ok(true),
        404 => Ok(false),
        other => bail!("{url} answered {other}; the mirror could not be checked (try again later)"),
    }
}

/// Whether a pinned URL still serves something (a one-byte range GET:
/// some servers refuse HEAD).
fn alive(url: &str) -> bool {
    matches!(status_of(&["-L", "-r", "0-0"], url), Ok(200 | 206))
}

/// The digests of `files` the mirror at `base` lacks.
pub fn missing(base: &str, files: &BTreeMap<String, Pinned>) -> Result<Vec<String>> {
    let hexes: Vec<&String> = files.keys().collect();
    let answers = parallel(&hexes, |hex| in_mirror(base, hex));
    let mut lacking = Vec::new();
    for (hex, answer) in hexes.into_iter().zip(answers) {
        if !answer? {
            lacking.push(hex.clone());
        }
    }
    Ok(lacking)
}

pub struct CheckArgs {
    pub repo: Option<PathBuf>,
    pub upstream: bool,
    pub mirror: Option<String>,
}

/// `mirror check`.
pub fn check(args: CheckArgs) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let repo = args.repo.unwrap_or_else(|| root.clone());
    let base = args.mirror.as_deref().unwrap_or(BASE);
    let files = collect(&repo)?;
    eprintln!("[step] asking {base} for {} pinned files", files.len());
    let lacking: BTreeSet<String> = missing(base, &files)?.into_iter().collect();
    for hex in &lacking {
        let pinned = &files[hex];
        println!("[missing] {} {hex} {}", pinned.name, pinned.url());
    }
    let mut gone_and_lost = 0;
    if args.upstream {
        eprintln!("[step] asking upstream for the {} pinned URLs", files.values().map(|p| p.urls.len()).sum::<usize>());
        let urls: Vec<(String, String)> = files
            .iter()
            .flat_map(|(hex, pinned)| pinned.urls.iter().map(move |url| (hex.clone(), url.clone())))
            .collect();
        let answers = parallel(&urls, |(_, url)| alive(url));
        for ((hex, url), alive) in urls.iter().zip(answers) {
            if alive {
                continue;
            }
            let held = !lacking.contains(hex);
            if !held {
                gone_and_lost += 1;
            }
            println!(
                "[gone upstream] {} {hex} {url} ({})",
                files[hex].name,
                if held { "the mirror has it" } else { "the mirror lacks it too" }
            );
        }
    }
    println!(
        "{} pinned files: {} in the mirror, {} missing",
        files.len(),
        files.len() - lacking.len(),
        lacking.len()
    );
    if !lacking.is_empty() {
        bail!(
            "{} pinned files are not in the mirror{}; run `cargo xtask mirror sync` to upload them",
            lacking.len(),
            if gone_and_lost > 0 {
                format!(" ({gone_and_lost} of them are gone upstream too: sync takes those from the builder store or the release parts, else relock)")
            } else {
                String::new()
            }
        );
    }
    Ok(())
}

/// Where a missing file came from.
enum Origin {
    Store,
    Upstream,
    Parts,
}

/// `mirror sync`.
pub fn sync() -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let files = collect(&root)?;
    eprintln!("[step] asking {BASE} for {} pinned files", files.len());
    let lacking = missing(BASE, &files)?;
    if lacking.is_empty() {
        println!("the mirror holds all {} pinned files", files.len());
        return Ok(());
    }
    eprintln!("[info] {} files are missing", lacking.len());
    gh_ready()?;

    let out = root.join(".artifacts/mirror-out/sha256");
    fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
    let store = root.join(".artifacts/store/sha256");
    let mut staged: Vec<(String, PathBuf, Origin)> = Vec::new();
    let mut still: Vec<String> = Vec::new();
    for hex in &lacking {
        let target = out.join(hex);
        if target.is_file() && sha256_file(&target)? == *hex {
            staged.push((hex.clone(), target, Origin::Store));
            continue;
        }
        let kept = store.join(hex);
        if kept.is_file() && sha256_file(&kept)? == *hex {
            fs::copy(&kept, &target).with_context(|| format!("copying {}", kept.display()))?;
            staged.push((hex.clone(), target, Origin::Store));
            continue;
        }
        if fetch_checked(&files[hex].urls, hex, &target)? {
            staged.push((hex.clone(), target, Origin::Upstream));
            continue;
        }
        still.push(hex.clone());
    }
    if !still.is_empty() {
        eprintln!("[step] {} files are in neither the store nor upstream; reading the published release parts", still.len());
        let found = from_parts(&root, &still, &out)?;
        for hex in found {
            still.retain(|h| *h != hex);
            staged.push((hex.clone(), out.join(&hex), Origin::Parts));
        }
    }

    let mut releases = mirror_releases()?;
    let mut uploaded = 0;
    for (hex, path, origin) in &staged {
        let tag = format!("sha256-{}", &hex[..2]);
        if !releases.contains(&tag) {
            create_release(&tag)?;
            releases.insert(tag.clone());
        }
        let from = match origin {
            Origin::Store => "builder store",
            Origin::Upstream => "upstream",
            Origin::Parts => "release parts",
        };
        if upload(&tag, path)? {
            uploaded += 1;
            println!("[uploaded] {} {hex} (from the {from})", files[hex].name);
        } else {
            println!("[present] {} {hex} (uploaded meanwhile)", files[hex].name);
        }
    }
    for hex in &still {
        println!("[lost] {} {hex} {}", files[hex].name, files[hex].url());
    }
    println!(
        "uploaded {uploaded} of {} missing files to {REPO}; staged copies are in {}",
        lacking.len(),
        rel(&root, &out)
    );
    if !still.is_empty() {
        bail!(
            "{} pinned files are in no source (builder store, upstream, release parts); the remedy is a relock \
             (cargo xtask base lock / base groups / base kernel-deps), which pins current builds",
            still.len()
        );
    }
    Ok(())
}

/// Download `urls` in turn into `target` until one serves bytes matching
/// `hex`. False when none does.
pub(super) fn fetch_checked(urls: &[String], hex: &str, target: &Path) -> Result<bool> {
    let partial = target.with_extension("partial");
    for url in urls {
        let ok = Command::new("curl")
            .args(["-fsSL", "--retry", "3", "--max-time", "1800", "-o"])
            .arg(&partial)
            .arg(url)
            .status()
            .context("running curl")?
            .success();
        if ok && sha256_file(&partial)? == hex {
            fs::rename(&partial, target)?;
            return Ok(true);
        }
        let _ = fs::remove_file(&partial);
    }
    Ok(false)
}

/// Unpack the parts of every published release until `wanted` are found;
/// copies each found file to `out/<hex>` and returns the digests found.
fn from_parts(root: &Path, wanted: &[String], out: &Path) -> Result<Vec<String>> {
    let tags = gh(&["release", "list", "-R", RELEASES, "--limit", "200", "--json", "tagName", "-q", ".[].tagName"])?;
    let work = root.join(".artifacts/mirror-out/parts");
    let mut found = Vec::new();
    for tag in tags.lines().map(str::trim).filter(|t| !t.is_empty()) {
        if found.len() == wanted.len() {
            break;
        }
        let _ = fs::remove_dir_all(&work);
        let download = work.join("download");
        let unpacked = work.join("unpacked");
        fs::create_dir_all(&download)?;
        fs::create_dir_all(&unpacked)?;
        eprintln!("[info] downloading the parts of {RELEASES} {tag}");
        let got = Command::new("gh")
            .args(["release", "download", tag, "-R", RELEASES, "-p", "parts-*.tar.zst", "-D"])
            .arg(&download)
            .status()
            .context("running gh")?;
        if !got.success() {
            eprintln!("[info] {tag} has no parts to download");
            continue;
        }
        for part in fs::read_dir(&download)? {
            let part = part?.path();
            let ok = Command::new("tar")
                .args(["--zstd", "-xf"])
                .arg(&part)
                .arg("-C")
                .arg(&unpacked)
                .status()
                .context("running tar")?
                .success();
            ensure!(ok, "unpacking {} failed", part.display());
        }
        for hex in wanted {
            if found.contains(hex) {
                continue;
            }
            let candidate = unpacked.join("sha256").join(hex);
            if candidate.is_file() && sha256_file(&candidate)? == *hex {
                fs::copy(&candidate, out.join(hex))?;
                found.push(hex.clone());
            }
        }
    }
    let _ = fs::remove_dir_all(&work);
    Ok(found)
}

/// Run `gh`, returning its standard output.
fn gh(args: &[&str]) -> Result<String> {
    let out = Command::new("gh")
        .args(args)
        .output()
        .context("running gh (install the GitHub CLI and run `gh auth login`)")?;
    if !out.status.success() {
        bail!("gh {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The mirror repository exists and `gh` can reach it.
fn gh_ready() -> Result<()> {
    gh(&["repo", "view", REPO, "--json", "name"]).map(|_| ()).map_err(|error| {
        crate::util::exit::missing(
            format!("{error:#}\n  sync uploads to the public repository {REPO} with a token that may write its releases"),
            format!("gh repo create {REPO} --public --description \"Pinned files of LevitateOS by SHA-256\", then gh auth login"),
        )
    })
}

/// The release tags the mirror has.
fn mirror_releases() -> Result<BTreeSet<String>> {
    Ok(gh(&["release", "list", "-R", REPO, "--limit", "300", "--json", "tagName", "-q", ".[].tagName"])?
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect())
}

fn create_release(tag: &str) -> Result<()> {
    gh(&[
        "release",
        "create",
        tag,
        "-R",
        REPO,
        "--title",
        tag,
        "--notes",
        &format!(
            "Pinned files of LevitateOS whose SHA-256 starts with {}. Each asset is named by the SHA-256 of its \
             bytes. Written by `cargo xtask mirror sync`; nothing is ever replaced or deleted.",
            &tag["sha256-".len()..]
        ),
    ])
    .map(|_| ())
}

/// Upload one file as an asset named by its digest, never replacing one.
/// False when the asset was there already.
fn upload(tag: &str, path: &Path) -> Result<bool> {
    let out = Command::new("gh")
        .args(["release", "upload", tag, "-R", REPO])
        .arg(path)
        .output()
        .context("running gh")?;
    if out.status.success() {
        return Ok(true);
    }
    let error = String::from_utf8_lossy(&out.stderr);
    if error.contains("already exists") {
        return Ok(false);
    }
    bail!("uploading {} to {REPO} {tag} failed: {}", path.display(), error.trim())
}

/// Make the mirror hold the one file `hex` that `url` serves (`release app-update`). Like
/// `sync`, it writes with the everyday `gh` login.
pub fn hold(root: &Path, url: &str, hex: &str) -> Result<()> {
    if super::release::is_trial() {
        eprintln!("[info] a trial: the mirror would hold {url}");
        return Ok(());
    }
    if in_mirror(BASE, hex)? {
        eprintln!("[info] {} is there already", object_url(BASE, hex));
        return Ok(());
    }
    gh_ready()?;
    let out = root.join(".artifacts/mirror-out");
    fs::create_dir_all(&out)?;
    let file = out.join(hex);
    ensure!(
        file.is_file() && sha256_file(&file)? == hex || fetch_checked(&[url.to_owned()], hex, &file)?,
        "{url} does not serve the file with the SHA-256 {hex}"
    );
    let tag = format!("sha256-{}", &hex[..2]);
    if !mirror_releases()?.contains(&tag) {
        create_release(&tag)?;
    }
    upload(&tag, &file)?;
    // GitHub answers 404 for a new asset for up to a few minutes.
    let since = std::time::Instant::now();
    while !in_mirror(BASE, hex)? {
        ensure!(
            since.elapsed().as_secs() < 600,
            "{} is not served ten minutes after the upload; run the command again",
            object_url(BASE, hex)
        );
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
    Ok(())
}

pub struct FetchArgs {
    pub repo: PathBuf,
    pub mirror: Option<String>,
}

/// `mirror fetch --repo PATH`.
pub fn fetch(args: FetchArgs) -> Result<()> {
    let repo = args.repo;
    ensure!(repo.is_dir(), "{} is not a directory; give the worktree of the release to rebuild", repo.display());
    let base = args.mirror.as_deref().unwrap_or(BASE);
    let files = collect(&repo)?;
    let store = repo.join(".artifacts/store/sha256");
    fs::create_dir_all(&store).with_context(|| format!("creating {}", store.display()))?;
    let wanted: Vec<(&String, &Pinned)> = files
        .iter()
        // The store holds each file under its digest, checked when written.
        .filter(|(hex, _)| !store.join(hex.as_str()).is_file())
        .collect();
    eprintln!(
        "[step] {} of {} pinned files are not in {}; fetching them from {base}",
        wanted.len(),
        files.len(),
        store.display()
    );
    let results = parallel(&wanted, |(hex, _)| fetch_checked(&[object_url(base, hex)], hex, &store.join(hex.as_str())));
    let mut failed = 0;
    for ((hex, pinned), result) in wanted.iter().zip(results) {
        match result {
            Ok(true) => {}
            Ok(false) => {
                failed += 1;
                println!("[not in mirror] {} {hex} {}", pinned.name, pinned.url());
            }
            Err(error) => {
                failed += 1;
                println!("[failed] {} {hex}: {error:#}", pinned.name);
            }
        }
    }
    println!("fetched {} files into {}", wanted.len() - failed, store.display());
    if failed > 0 {
        bail!(
            "{failed} files could not be fetched from the mirror; `cargo xtask mirror check --repo {}` lists what it lacks",
            repo.display()
        );
    }
    Ok(())
}

/// The closing line of `base lock`, `base groups` and `base kernel-deps`:
/// how many pinned files the mirror lacks. Prints, never fails.
///
/// Nothing is ever deleted from the mirror, so a file seen there is written down in
/// `.artifacts/mirror-seen` and not asked for after the next relock (asking for all 3,100
/// took half a minute or more). `mirror check`, `mirror sync` and the release gate ask for every file.
pub fn after_relock() {
    let result = crate::util::repo::repo_root().and_then(|root| {
        let seen_file = root.join(".artifacts/mirror-seen");
        let seen_text = fs::read_to_string(&seen_file).unwrap_or_default();
        let seen: BTreeSet<&str> = seen_text.lines().collect();
        let mut files = collect(&root)?;
        let known: String = files.keys().filter(|hex| seen.contains(hex.as_str())).map(|hex| format!("{hex}\n")).collect();
        files.retain(|hex, _| !seen.contains(hex.as_str()));
        let lacking = missing(BASE, &files)?;
        let found: String = files.keys().filter(|hex| !lacking.contains(hex)).map(|hex| format!("{hex}\n")).collect();
        // Only a memory: without it the next relock asks again.
        let _ = fs::write(&seen_file, format!("{known}{found}"));
        Ok(lacking.len())
    });
    match result {
        Ok(0) => println!("every pinned file is in the mirror"),
        Ok(lacking) => {
            println!("{lacking} new files are not in the mirror yet; run cargo xtask mirror sync")
        }
        Err(error) => println!("the mirror could not be checked ({error:#}); run cargo xtask mirror check"),
    }
}

/// The mirror gate of `release publish` (D5): refuse while the tree at
/// `root` pins files the mirror lacks, unless `skip`. Called by
/// `release::publish` after its provenance step.
pub fn publish_gate(root: &Path, skip: bool) -> Result<()> {
    if skip {
        eprintln!(
            "[warn] --skip-mirror-check: the mirror was not checked. If it lacks a file this release pins, users \
             of this release may later be unable to reinstall a group once upstream drops that file"
        );
        return Ok(());
    }
    let files = collect(root)?;
    eprintln!("[info] checking that {BASE} holds the {} files this release pins", files.len());
    let lacking = missing(BASE, &files)?;
    if lacking.is_empty() {
        return Ok(());
    }
    for hex in lacking.iter().take(20) {
        eprintln!("  [missing] {} {hex} {}", files[hex].name, files[hex].url());
    }
    if lacking.len() > 20 {
        eprintln!("  ... and {} more (cargo xtask mirror check lists all)", lacking.len() - 20);
    }
    bail!(
        "the mirror lacks {} files this release pins; run `cargo xtask mirror sync`, then publish again. \
         --skip-mirror-check publishes anyway, and users may then be unable to reinstall groups once upstream \
         drops those files",
        lacking.len()
    )
}

/// Tag the superproject commit a release was built from as `<os>-<serial>`
/// and push the tag, so the release can be rebuilt from it (`mirror fetch`).
/// An existing tag on the same commit is left as it is; on another commit it
/// is refused. Called by `release::publish` once the channel is pushed.
pub fn tag_release(root: &Path, os: &str, serial: u64, commit: &str) -> Result<()> {
    let tag = format!("{os}-{serial}");
    let existing = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "-q", "--verify", &format!("refs/tags/{tag}^{{commit}}")])
        .output()
        .context("running git")?;
    if existing.status.success() {
        let at = String::from_utf8_lossy(&existing.stdout).trim().to_owned();
        ensure!(
            at == commit,
            "the tag {tag} already names {at}, not {commit}; a serial is published once. Check which commit \
             {tag} was built from before moving the tag by hand"
        );
    } else {
        let made = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["tag", "-a", &tag, commit, "-m", &format!("{os} release serial {serial}")])
            .status()
            .context("running git")?;
        ensure!(made.success(), "git tag {tag} failed");
    }
    let pushed = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["push", "origin", &format!("refs/tags/{tag}")])
        .status()
        .context("running git")?;
    ensure!(pushed.success(), "pushing the tag {tag} failed; push it with git push origin {tag}");
    println!("tagged {commit} as {tag} and pushed the tag");
    Ok(())
}
