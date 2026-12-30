//! The versions the recipes in `recipes/` pin themselves: other people's programs. [`look`] asks
//! each one's maker for the newest stable release, for every recipe a system can install, and
//! [`apply`] moves the pins: version, address, and the SHA-256 of what was downloaded, held
//! against the maker's own published list or signature where there is one. [`try_build`] then
//! builds the changed recipe.
//!
//! A recipe that nobody can ask about, or whose newest release needs more than new pins, is a
//! [`Problem`] and never skipped. The packages of the distribution (`.pins`) follow the locks
//! (`base groups`), and our own programs are `check::PREBUILT_PINS`.

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::latest::{Problem, curl_bytes, curl_get, github_latest_tag, is_newer, problem};
use super::{apk_lock, base};

const OWN: &str = "https://github.com/LevitateOS/prebuilt/releases/download/";
/// The packages of the desktop runtime have their own generator.
const RUNTIME: &str = "desktop-runtime";

/// A newer release, and the texts of the recipe that change with it, applied in this order.
pub struct Move {
    pub name: String,
    pub from: String,
    pub to: String,
    replace: Vec<(String, String)>,
}

impl Move {
    pub fn id(&self) -> String {
        format!("pin:{}", self.name)
    }
}

struct Pinned {
    name: String,
    /// `PACKAGE.version`; `None` when the group's `.pins` has it.
    version: Option<String>,
    /// `UPSTREAM`: the GitHub repository and the prefix of its tags.
    github: Option<(String, String)>,
    urls: Vec<String>,
}

fn code_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|line| !line.trim_start().starts_with("//"))
}

fn url_of(line: &str) -> Option<&str> {
    line.trim_start().strip_prefix("url: \"")?.split('"').next()
}

/// The recipes `os_id` can install.
fn recipes(root: &Path, os_id: &str) -> Result<Vec<Pinned>> {
    let package = Regex::new(r#"(?m)^const PACKAGE\s*=\s*#\{\s*name:\s*"([^"]+)"(?:\s*,\s*version:\s*"([^"]+)")?"#).unwrap();
    let upstream = Regex::new(r#"(?m)^const UPSTREAM\s*=\s*#\{\s*github:\s*"([^"]+)"(?:\s*,\s*prefix:\s*"([^"]+)")?"#).unwrap();
    let mut paths: Vec<PathBuf> = fs::read_dir(root.join("recipes"))?.map(|e| Ok(e?.path())).collect::<Result<_>>()?;
    paths.retain(|path| path.extension().is_some_and(|e| e == "rhai"));
    paths.sort();
    let mut found = Vec::new();
    for path in paths {
        let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        // `os-facts.rhai` is a module, not a recipe.
        let Some(names) = package.captures(&text) else { continue };
        let systems = base::declared_systems(&text);
        if !systems.is_empty() && !systems.iter().any(|system| system == os_id) {
            continue;
        }
        found.push(Pinned {
            name: names[1].to_string(),
            version: names.get(2).map(|m| m.as_str().to_string()),
            github: upstream
                .captures(&text)
                .map(|c| (c[1].to_string(), c.get(2).map(|m| m.as_str().to_string()).unwrap_or_default())),
            urls: code_lines(&text).filter_map(url_of).map(str::to_string).collect(),
        });
    }
    Ok(found)
}

/// Every pin with a newer release, and what could not be found out or needs a person.
pub fn look(root: &Path, os_id: &str) -> (Vec<Move>, Vec<Problem>) {
    let recipes = match recipes(root, os_id) {
        Ok(recipes) => recipes,
        Err(error) => return (Vec::new(), vec![problem("pins", format!("the recipes cannot be read: {error:#}"))]),
    };
    let answers = crate::util::parallel::map(&recipes, |recipe| newest(root, recipe));
    let (mut moves, mut problems) = (Vec::new(), Vec::new());
    for (recipe, answer) in recipes.iter().zip(answers) {
        match answer {
            Ok(Some(newer)) => moves.push(newer),
            Ok(None) => {}
            Err(error) => problems.push(problem(format!("pin:{}", recipe.name), format!("program {}: {error:#}", recipe.name))),
        }
    }
    (moves, problems)
}

fn newest(root: &Path, recipe: &Pinned) -> Result<Option<Move>> {
    let make = |from: &str, to: &str, replace| Move { name: recipe.name.clone(), from: from.into(), to: to.into(), replace };
    if recipe.name == RUNTIME {
        return Ok(runtime_is_stale(root)?.then(|| make("its Fedora packages", "today's", Vec::new())));
    }
    if recipe.urls.is_empty() {
        return Ok(None);
    }
    if let Some(own) = recipe.urls.iter().find(|url| url.starts_with(OWN)) {
        let asset = own.rsplit('/').next().unwrap_or_default();
        ensure!(
            super::check::PREBUILT_PINS.iter().any(|(_, _, _, assets)| assets.iter().any(|(_, known)| *known == asset)),
            "it takes our own {asset}, which PREBUILT_PINS in xtask/src/tasks/check.rs does not have, so nothing sees when it is old"
        );
        return Ok(None);
    }
    match recipe.name.as_str() {
        "backup" | "codecs" | "firefox-codecs" => return packages(recipe),
        "gxx" => {
            // The C++ half of the compiler image: the same build of GCC, from the same Rocky release.
            ensure!(
                recipe.urls.iter().filter(|url| url.ends_with(".rpm")).all(|url| url.starts_with(base::ROCKY)),
                "its packages are not from {}, the release of the compiler image",
                base::ROCKY
            );
            return Ok(None);
        }
        _ => {}
    }
    let old = match &recipe.version {
        Some(version) => version.clone(),
        None => {
            let named = Regex::new(r"(?:/v|_|corepack-)(\d+(?:\.[0-9a-z]+)+?)(?:/|_amd64\.deb|\.tar\.gz|\.tgz)").unwrap();
            let version = recipe.urls.iter().find_map(|url| named.captures(url));
            version.map(|c| c[1].to_string()).context("no version can be read from its addresses")?
        }
    };
    let new = released(recipe, &old)?;
    if !is_newer(&new, &old) {
        return Ok(None);
    }
    let replace = match recipe.name.as_str() {
        "antigravity" => bail!(
            "pinned {old}, newest stable is {new}. The recipe holds digests and positions of files inside the download, so a \
             person moves it: change recipes/antigravity.rhai, then run \
             python3 -I recipes/generators/check-upstream-signatures.py --only antigravity"
        ),
        "python" => {
            let halves = |version: &str| -> Result<(String, String)> {
                version.split_once('+').map(|(v, date)| (v.into(), date.into())).context("a Python version is VERSION+DATE")
            };
            let ((old, old_date), (new, new_date)) = (halves(&old)?, halves(&new)?);
            vec![(old, new), (old_date, new_date)]
        }
        // A version like 1.11.0-1 counts changes of the recipe behind the maker's own version.
        _ if !recipe.urls.iter().any(|url| url.contains(&old)) => {
            let plain = old.rsplit_once('-').map(|(plain, _)| plain).unwrap_or(&old).to_string();
            ensure!(recipe.urls.iter().any(|url| url.contains(&plain)), "its addresses do not name its version {old}");
            vec![(old.clone(), format!("{new}-1")), (plain, new.clone())]
        }
        _ => vec![(old.clone(), new.clone())],
    };
    Ok(Some(make(&old, &new, replace)))
}

/// The newest stable release its maker names.
fn released(recipe: &Pinned, old: &str) -> Result<String> {
    if let Some((repo, prefix)) = &recipe.github {
        let tag = github_latest_tag(repo)?;
        return tag
            .strip_prefix(prefix.as_str())
            .map(str::to_string)
            .with_context(|| format!("newest release tag `{tag}` of {repo} does not start with `{prefix}`"));
    }
    let json = |url: &str| -> Result<String> {
        let answer: Value = serde_json::from_str(&curl_get(url)?).with_context(|| format!("{url} is not JSON"))?;
        answer["version"].as_str().map(str::to_string).with_context(|| format!("{url} names no version"))
    };
    match recipe.name.as_str() {
        "claude-code" => Ok(curl_get("https://downloads.claude.ai/claude-code-releases/latest")?.trim().to_string()),
        "muse" => json("https://api.meta.ai/muse-code/channels/muse-stable"),
        "dev-node" => json("https://registry.npmjs.org/corepack/latest"),
        "go" => {
            let body = curl_get("https://go.dev/VERSION?m=text")?;
            let first = body.lines().next().unwrap_or_default().trim();
            first.strip_prefix("go").map(str::to_string).with_context(|| format!("go.dev names no version: {first}"))
        }
        // Of the minor line the recipe is written for (3.14): it names that line's files.
        "python" => {
            let line = old.rsplit_once('+').and_then(|(v, _)| v.rsplit_once('.')).context("a Python version is VERSION+DATE")?.0;
            let date = github_latest_tag("astral-sh/python-build-standalone")?;
            let sums = curl_get(&published("python", &format!("+{date}")).context("no list")?)?;
            let file = Regex::new(&format!(
                r"cpython-({}\.\d+\+\d+)-x86_64-unknown-linux-gnu-install_only_stripped\.tar\.gz",
                regex::escape(line)
            ))
            .unwrap();
            file.captures(&sums).map(|c| c[1].to_string()).with_context(|| format!("release {date} has no Python {line}"))
        }
        "chrome" => {
            let xml = listing(&published("chrome", "").context("no list")?)?;
            let build = Regex::new(
                r#"(?s)<name>google-chrome-stable</name>.*?<version\s+epoch="[^"]*"\s+ver="([^"]+)"\s+rel="([^"]+)""#,
            )
            .unwrap();
            // The index can hold older builds beside the newest.
            build
                .captures_iter(&xml)
                .map(|c| format!("{}-{}", &c[1], &c[2]))
                .reduce(|best, next| if is_newer(&next, &best) { next } else { best })
                .context("Google's index has no google-chrome-stable")
        }
        "antigravity" => {
            let page = curl_get("https://antigravity.google/download/")?;
            let file = Regex::new(r"antigravity-hub/([0-9.]+)-[0-9]+/linux-x64/Antigravity\.tar\.gz").unwrap();
            file.captures(&page).map(|c| c[1].to_string()).context("antigravity.google/download names no Linux download")
        }
        "onlyoffice" => {
            let tag = github_latest_tag("ONLYOFFICE/DesktopEditors")?;
            Ok(tag.strip_prefix('v').unwrap_or(&tag).to_string())
        }
        "spotify" => debian_version(&published("spotify", "").context("no list")?, "spotify-client"),
        "steam" => debian_version("https://repo.steampowered.com/steam/dists/stable/steam/source/Sources.gz", "steam"),
        _ => bail!(
            "nobody can be asked for its newest release: the recipe has no UPSTREAM, and xtask/src/tasks/recipe_pins.rs \
             (`released`) does not know it"
        ),
    }
}

/// The version of a package in a Debian index, without the epoch.
fn debian_version(url: &str, package: &str) -> Result<String> {
    let text = listing(url)?;
    let entry = text
        .split("\n\n")
        .find(|entry| entry.lines().any(|line| line.strip_prefix("Package: ") == Some(package)))
        .with_context(|| format!("{url} has no {package}"))?;
    let version = entry.lines().find_map(|line| line.strip_prefix("Version: ")).context("an entry without a version")?;
    Ok(version.split_once(':').map_or(version, |(_, v)| v).to_string())
}

/// The list in which the maker publishes the SHA-256 of a release's files.
fn published(name: &str, version: &str) -> Option<String> {
    Some(match name {
        "claude-code" => format!("https://downloads.claude.ai/claude-code-releases/{version}/manifest.json"),
        "muse" => format!("https://lookaside.facebook.com/lookaside/muse/download/?channel=muse&version={version}&file=manifest.json"),
        "go" => "https://go.dev/dl/?mode=json".into(),
        "python" => format!(
            "https://github.com/astral-sh/python-build-standalone/releases/download/{}/SHA256SUMS",
            version.rsplit('+').next()?
        ),
        "chrome" => "https://dl.google.com/linux/chrome/rpm/stable/x86_64/repodata/primary.xml.gz".into(),
        "spotify" => "https://repository.spotify.com/dists/stable/non-free/binary-amd64/Packages".into(),
        _ => return None,
    })
}

fn listing(url: &str) -> Result<String> {
    if !url.ends_with(".gz") {
        return curl_get(url);
    }
    let mut text = String::new();
    flate2::read::GzDecoder::new(&curl_bytes(url)?[..]).read_to_string(&mut text)?;
    Ok(text)
}

/// `backup`, `codecs` and `firefox-codecs` take packages of Fedora, RPM Fusion and Alpine that no lock holds: the
/// newest build of each, from the repositories its address is from.
fn packages(recipe: &Pinned) -> Result<Option<Move>> {
    let fedora = Regex::new(r"\.fc(\d+)\.[a-z0-9_]+\.rpm$").unwrap();
    let alpine = Regex::new(r"/alpine/(v[0-9.]+)/").unwrap();
    let mut indexes: BTreeMap<String, BTreeMap<String, base::Rpm>> = BTreeMap::new();
    let mut replace = Vec::new();
    // Old and new version of each package, without the build number.
    let mut versions: Vec<(String, String)> = Vec::new();
    let mut version = recipe.version.clone().context("PACKAGE has no version")?;
    let from = version.clone();
    for url in &recipe.urls {
        let file = url.rsplit('/').next().unwrap_or_default();
        let mut parts = file.rsplitn(3, '-');
        let (_, was, name) = (parts.next(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let (now, new_url) = if let Some(release) = fedora.captures(file) {
            let release = &release[1];
            let fusion = url.starts_with(RPM_FUSION);
            let from = if fusion { RPM_FUSION } else { base::MIRROR };
            if !indexes.contains_key(from) {
                indexes.insert(from.into(), rpm_index(from, release)?);
            }
            let build = indexes[from].get(name).cloned().with_context(|| format!("{from} has no {name} for Fedora {release}"))?;
            if fusion && name == "libavcodec-freeworld" {
                if !indexes.contains_key(base::MIRROR) {
                    indexes.insert(base::MIRROR.into(), rpm_index(base::MIRROR, release)?);
                }
                let own = indexes[base::MIRROR].get("libavcodec-free").context("Fedora has no libavcodec-free")?;
                ensure!(
                    own.version == build.version,
                    "it must be the FFmpeg version of the system, which is {} in Fedora, but RPM Fusion has {}",
                    own.version,
                    build.version
                );
                version = format!("{}-{}", build.version, build.release);
            }
            (build.version.clone(), build.url.clone())
        } else if let Some(release) = alpine.captures(url) {
            let (nv, new_url) = apk_lock::newest(&release[1], name)?;
            let now = nv.strip_prefix(&format!("{name}-")).and_then(|v| v.rsplit_once('-')).context("an odd Alpine version")?;
            (now.0.to_string(), new_url)
        } else {
            continue;
        };
        versions.push((was.to_string(), now));
        if *url != new_url {
            replace.push((url.clone(), new_url));
        }
    }
    // The licence text, from the maker's tag of the version a package has.
    for url in recipe.urls.iter().filter(|url| url.starts_with("https://raw.githubusercontent.com/")) {
        let (was, now) = versions
            .iter()
            .find(|(was, _)| url.contains(&format!("/v{was}/")))
            .with_context(|| format!("none of its packages has the version in {url}"))?;
        if was != now {
            replace.push((url.clone(), url.replace(&format!("/v{was}/"), &format!("/v{now}/"))));
        }
    }
    if replace.is_empty() {
        return Ok(None);
    }
    if recipe.name == "backup" {
        version = dated(&from);
    }
    if version != from {
        replace.push((format!("version: \"{from}\""), format!("version: \"{version}\"")));
    }
    Ok(Some(Move { name: recipe.name.clone(), from, to: version, replace }))
}

const RPM_FUSION: &str = "https://download1.rpmfusion.org/free/fedora";

/// The newest build of each package of a Fedora release and its updates, at `mirror`.
fn rpm_index(mirror: &str, release: &str) -> Result<BTreeMap<String, base::Rpm>> {
    let mut newest = BTreeMap::new();
    base::primary_index(&format!("{mirror}/releases/{release}/Everything/x86_64/os/"), &mut newest)?;
    let updates = if mirror == RPM_FUSION { format!("{mirror}/updates/{release}/x86_64/") } else { format!("{mirror}/updates/{release}/Everything/x86_64/") };
    base::primary_index(&updates, &mut newest)?;
    Ok(newest)
}

fn runtime_generator(root: &Path, check: bool) -> Result<std::process::Output> {
    let script = root.join("recipes/generators/desktop-runtime-pins.py");
    let mut command = Command::new("timeout");
    command.args(["-k", "5", "1200", "python3", "-I"]).arg(&script);
    if check {
        command.arg("--check");
    }
    command.output().with_context(|| format!("running {}", script.display()))
}

/// Whether a package of the desktop runtime has a newer build; the date in the file is no reason.
fn runtime_is_stale(root: &Path) -> Result<bool> {
    let out = runtime_generator(root, true)?;
    let (names, said) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    ensure!(
        out.status.success() || !names.trim().is_empty() || said.contains("~ header only"),
        "its generator failed: {}",
        said.trim()
    );
    Ok(!names.trim().is_empty())
}

/// `old` to `new` where `old` is not a piece of a longer number or version.
fn replace_whole(text: &str, old: &str, new: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(old) {
        let (before, after) = (&rest[..at], &rest[at + old.len()..]);
        let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        let mut left = before.chars().rev();
        let last = left.next();
        let mut right = after.chars();
        let first = right.next();
        let piece = digit(last) || (last == Some('.') && digit(left.next())) || digit(first) || (first == Some('.') && digit(right.next()));
        out.push_str(before);
        out.push_str(if piece { old } else { new });
        rest = after;
    }
    out + rest
}

/// Write the move into the recipe, with the checksums of what its new addresses give. The files
/// written; nothing is written when a download or a check fails.
pub fn apply(root: &Path, newer: &Move) -> Result<()> {
    let name = &newer.name;
    if name == RUNTIME {
        let out = runtime_generator(root, false)?;
        ensure!(out.status.success(), "its generator failed: {}", String::from_utf8_lossy(&out.stderr).trim());
        return Ok(());
    }
    let path = root.join(format!("recipes/{name}.rhai"));
    let before = fs::read_to_string(&path)?;
    let mut lines: Vec<String> = before.lines().map(str::to_string).collect();
    for line in &mut lines {
        // Comments keep what was true when they were written, but for the line that names the version.
        if !line.trim_start().starts_with("//") || line.starts_with("// Upstream version:") {
            for (old, new) in &newer.replace {
                *line = replace_whole(line, old, new);
            }
        }
    }
    let list = published(name, &newer.to).map(|url| listing(&url)).transpose()?;
    let cache = tempfile::tempdir()?;
    // Bytes to download for every system, and for one C library more.
    let mut bytes: BTreeMap<String, u64> = BTreeMap::new();
    for (at, old) in before.lines().enumerate() {
        let (Some(old), Some(url)) = (url_of(old), url_of(&lines[at]).map(str::to_string)) else { continue };
        if old == url {
            continue;
        }
        let end = (at..lines.len()).find(|i| lines[*i].trim_start().starts_with('}')).context("a source without an end")?;
        let field = |lines: &[String], key: &str| (at..end).find(|i| lines[*i].trim_start().starts_with(key));
        let (sha, size) = download(&url, cache.path())?;
        if let Some(list) = &list {
            ensure!(list.contains(&sha), "what {url} gives has SHA-256 {sha}, which is not in the list its maker publishes");
        }
        let pin = field(&lines, "sha256: \"").with_context(|| format!("no sha256 below {url}"))?;
        let was = lines[pin].split('"').nth(1).unwrap_or_default().to_string();
        lines[pin] = lines[pin].replace(&was, &sha);
        let libc = field(&lines, "libc: \"").and_then(|i| lines[i].split('"').nth(1)).unwrap_or_default().to_string();
        *bytes.entry(libc).or_default() += size;
    }
    let all = bytes.remove("").unwrap_or(0);
    raise_limit(&mut lines, all + bytes.into_values().max().unwrap_or(0));
    fs::write(&path, lines.join("\n") + "\n")?;
    if fs::read_to_string(&path)?.contains("const PACKAGES") {
        bump_version(root, name)?;
    }
    // The makers of these sign what they publish; the script checks the whole chain.
    if matches!(name.as_str(), "codecs" | "firefox-codecs" | "steam") {
        let out = Command::new("timeout")
            .args(["-k", "5", "1200", "python3", "-I"])
            .arg(root.join("recipes/generators/check-upstream-signatures.py"))
            .args(["--only", name])
            .output()?;
        ensure!(out.status.success(), "its signature check failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

/// `NEEDS.network_max_bytes` at least `bytes`, with a twentieth to spare, in whole MiB.
fn raise_limit(lines: &mut [String], bytes: u64) {
    for line in lines {
        let Some(limit) = line.trim_start().strip_prefix("network_max_bytes: ") else { continue };
        let digits: String = limit.chars().take_while(char::is_ascii_digit).collect();
        if digits.parse::<u64>().is_ok_and(|limit| limit < bytes) {
            *line = line.replacen(&digits, &((bytes + bytes / 20).div_ceil(1 << 20) << 20).to_string(), 1);
        }
        return;
    }
}

/// The SHA-256 and size of what `url` gives.
pub fn download(url: &str, folder: &Path) -> Result<(String, u64)> {
    eprintln!("[step] Download {url}");
    let file = folder.join("download");
    base::curl(url, &file)?;
    let found = (base::sha256_file(&file)?, fs::metadata(&file)?.len());
    fs::remove_file(&file)?;
    Ok(found)
}

/// The date as a version, above `before`.
fn dated(before: &str) -> String {
    super::release::app_update::dated_version(before, &super::gate::utc(super::fresh::now())[..10])
}

/// A new date version for a recipe that changed: in its `.pins`, or in `PACKAGE`.
pub fn bump_version(root: &Path, name: &str) -> Result<()> {
    let pins = root.join(format!("recipes/{name}.pins"));
    let (path, pattern) = if pins.is_file() {
        (pins, r"(?m)^version ([0-9.]+)$")
    } else {
        (root.join(format!("recipes/{name}.rhai")), r#"(?m)^const PACKAGE = #\{[^}]*version: "([0-9.]+)""#)
    };
    let text = fs::read_to_string(&path)?;
    let at = Regex::new(pattern).unwrap().captures(&text).and_then(|c| c.get(1)).map(|m| m.range());
    let at = at.with_context(|| format!("{} has no date version", path.display()))?;
    let version = dated(&text[at.clone()]);
    fs::write(&path, format!("{}{version}{}", &text[..at.start], &text[at.end..]))?;
    Ok(())
}

/// Build the recipe as it is now, in a folder of its own, without the recipes it depends on: what
/// it downloads, unpacks and places. Nothing is installed. One without a glibc build, and the
/// desktop runtime, which is built inside Ginux, are only read, and that is said.
pub fn try_build(root: &Path, name: &str) -> Result<()> {
    let bin = crate::util::repo::cargo_bin(root, "levitate-recipe", "recipe")?;
    let dir = tempfile::tempdir()?;
    let deps = Regex::new(r"(?m)^let deps = \[[^\]]*\]").unwrap();
    let about = Regex::new(r"(?m)^    libc: \[([^\]]*)\]").unwrap();
    let copies = dir.path().join("recipes");
    fs::create_dir(&copies)?;
    let mut here = name != RUNTIME;
    for entry in fs::read_dir(root.join("recipes"))? {
        let path = entry?.path();
        let (Some(file), Some(kind)) = (path.file_name(), path.extension().and_then(|e| e.to_str())) else { continue };
        match kind {
            "rhai" => {
                let text = fs::read_to_string(&path)?;
                if file.to_str() == Some(&format!("{name}.rhai")) {
                    here &= about.captures(&text).is_none_or(|c| c[1].contains("\"glibc\""));
                }
                fs::write(copies.join(file), deps.replace(&text, "let deps = []").as_bytes())?;
            }
            "pins" | "svg" => {
                fs::copy(&path, copies.join(file))?;
            }
            _ => {}
        }
    }
    if here {
        eprintln!("[step] Try recipes/{name}.rhai");
    } else {
        eprintln!("[warn] recipes/{name}.rhai cannot be built here: its new pins are checked, the recipe is only read");
    }
    let mut command = Command::new("timeout");
    command.args(["-k", "5", "1800"]).arg(bin).arg("--recipes-path").arg(&copies);
    command.arg("--state-dir").arg(dir.path().join("state")).arg("--package-root").arg(dir.path().join("programs"));
    command.arg(if here { "build" } else { "info" }).arg(copies.join(format!("{name}.rhai")));
    let out = command.output().context("running recipe")?;
    ensure!(
        out.status.success(),
        "recipes/{name}.rhai no longer works with its new pins: {}",
        String::from_utf8_lossy(&out.stderr).lines().rfind(|l| !l.trim().is_empty()).unwrap_or("recipe failed")
    );
    Ok(())
}
