//! `check latest`: everything a release must hold, in one plain list, and the stamp the
//! build gate reads so that no image starts while the list is non-empty or the last check
//! is older than a day.

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// A latest check is good for this long (the brief: 24 hours).
pub const MAX_AGE_SECS: u64 = 24 * 60 * 60;
const STAMP_DIR: &str = ".artifacts/latest";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Problem {
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stamp {
    distro: String,
    checked_at: u64,
    lock_hashes: BTreeMap<String, String>,
    problems: Vec<Problem>,
}

fn problem(id: impl Into<String>, text: impl Into<String>) -> Problem {
    Problem { id: id.into(), text: text.into() }
}

/// The lock files of a distro, hashed so a relock after `check latest` is noticed.
fn lock_hashes(root: &Path, distro: &str) -> BTreeMap<String, String> {
    let dir = root.join("distro/builder/os-recipes/sources");
    let mut hashes = BTreeMap::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return hashes;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&format!("{distro}-")) && name.ends_with("-lock.rhai") {
            if let Ok(bytes) = fs::read(entry.path()) {
                let mut hasher = Sha256::new();
                hasher.update(&bytes);
                hashes.insert(name, hex(&hasher.finalize()));
            }
        }
    }
    hashes
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn stamp_path(root: &Path, distro: &str) -> PathBuf {
    root.join(STAMP_DIR).join(format!("{distro}.json"))
}

fn curl_get(url: &str) -> Result<String> {
    let out = Command::new("timeout")
        .args(["-k", "3", "30", "curl", "-fsSL", "--retry", "1", "--connect-timeout", "10", "--max-time", "25", url])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("running curl for {url}"))?;
    if !out.status.success() {
        bail!("could not read {url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn curl_bytes(url: &str) -> Result<Vec<u8>> {
    let out = Command::new("timeout")
        .args(["-k", "3", "30", "curl", "-fsSL", "--retry", "1", "--connect-timeout", "10", "--max-time", "25", url])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("running curl for {url}"))?;
    if !out.status.success() {
        bail!("could not read {url}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(out.stdout)
}

fn github_latest_tag(repo: &str) -> Result<String> {
    let url = format!("https://github.com/{repo}/releases/latest");
    let out = Command::new("timeout")
        .args([
            "-k", "3", "25", "curl", "-fsSIL", "-o", "/dev/null", "-w", "%{url_effective}", "--connect-timeout", "10",
            "--max-time", "20", &url,
        ])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("running curl for {url}"))?;
    if !out.status.success() {
        bail!("could not ask GitHub for the newest release of {repo}: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let final_url = String::from_utf8_lossy(&out.stdout).trim().to_string();
    final_url
        .rsplit_once("/tag/")
        .map(|(_, tag)| tag.trim().to_string())
        .filter(|tag| !tag.is_empty())
        .with_context(|| format!("GitHub's answer for {repo} named no release tag ({final_url})"))
}

/// Not a duplicate of Recipe's helper on purpose: xtask is a separate crate and the rule must
/// hold even when Recipe is old.
pub fn is_newer(latest: &str, current: &str) -> bool {
    fn chunks(version: &str) -> Vec<(bool, &str)> {
        let mut out = Vec::new();
        let mut start = 0;
        let mut digits = None;
        for (at, character) in version.char_indices() {
            if !character.is_ascii_alphanumeric() {
                if let Some(is_digits) = digits.take() {
                    out.push((is_digits, &version[start..at]));
                }
                continue;
            }
            let is_digits = character.is_ascii_digit();
            match digits {
                Some(previous) if previous == is_digits => {}
                Some(previous) => {
                    out.push((previous, &version[start..at]));
                    start = at;
                    digits = Some(is_digits);
                }
                None => {
                    start = at;
                    digits = Some(is_digits);
                }
            }
        }
        if let Some(is_digits) = digits {
            out.push((is_digits, &version[start..]));
        }
        out
    }
    let (latest, current) = (chunks(latest), chunks(current));
    for (new, old) in latest.iter().zip(&current) {
        let order = match (new.0, old.0) {
            (true, true) => {
                let (new, old) = (new.1.trim_start_matches('0'), old.1.trim_start_matches('0'));
                new.len().cmp(&old.len()).then_with(|| new.cmp(old))
            }
            (true, false) => std::cmp::Ordering::Greater,
            (false, true) => std::cmp::Ordering::Less,
            (false, false) => new.1.cmp(old.1),
        };
        if order != std::cmp::Ordering::Equal {
            return order == std::cmp::Ordering::Greater;
        }
    }
    latest.len() > current.len()
}

fn clean_version(text: &str) -> String {
    text.trim().split_whitespace().next().unwrap_or("").to_string()
}

fn kernel_problems(_root: &Path, _distro: &str, variant: &distro_contract::Variant) -> Vec<Problem> {
    let pin = match distro_builder::kernel::pin(variant) {
        Ok(pin) => pin,
        Err(error) => return vec![problem("kernel", format!("kernel: cannot read the pin: {error:#}"))],
    };
    let body = match curl_get("https://www.kernel.org/releases.json") {
        Ok(body) => body,
        Err(error) => return vec![problem("kernel", format!("kernel: {error:#}"))],
    };
    let json: Value = match serde_json::from_str(&body) {
        Ok(value) => value,
        Err(error) => return vec![problem("kernel", format!("kernel: kernel.org releases.json is not JSON: {error}"))],
    };
    let line = variant.contract.profile.kernel_line.as_str();
    let mut versions: Vec<String> = Vec::new();
    for release in json["releases"].as_array().into_iter().flatten() {
        let moniker = release["moniker"].as_str().unwrap_or_default();
        let version = release["version"].as_str().unwrap_or_default();
        let iseol = release["iseol"].as_bool().unwrap_or(false);
        let wanted = match line {
            "latest" => moniker == "stable",
            "lts" => moniker == "longterm" && !iseol,
            _ => false,
        };
        if wanted && !version.is_empty() {
            versions.push(version.to_string());
        }
    }
    let newest = versions.into_iter().fold(String::new(), |best, version| {
        if best.is_empty() || is_newer(&version, &best) { version } else { best }
    });
    if newest.is_empty() {
        return vec![problem("kernel", format!("kernel: kernel.org listed no newest {line} kernel"))];
    }
    if is_newer(&newest, &pin.version) {
        vec![problem(
            "kernel",
            format!(
                "kernel: {} pins {} {}, but the newest {} kernel on kernel.org is {}",
                variant.contract.identity.os_name, pin.version, line, line, newest
            ),
        )]
    } else {
        Vec::new()
    }
}

fn lock_problems(root: &Path, distro: &str) -> Vec<Problem> {
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return vec![problem("locks", format!("locks: cannot find this program: {error}"))],
    };
    let out = Command::new("timeout")
        .args(["-k", "5", "100"])
        .arg(&exe)
        .args(["base", "lock", distro, "--check"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output();
    let out = match out {
        Ok(out) => out,
        Err(error) => return vec![problem("locks", format!("locks: could not run the lock check: {error}"))],
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    for line in stdout.lines() {
        let text = line.trim();
        if text.is_empty() || text.starts_with("warning:") {
            continue;
        }
        let name = text.split(':').next().unwrap_or(text).trim();
        problems.push(problem(format!("lock:{name}"), format!("lock {text}")));
    }
    if problems.is_empty() {
        let why = stderr
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty() && !line.starts_with("[step]"))
            .unwrap_or("the lock check failed");
        problems.push(problem("locks", format!("locks: {why}")));
    }
    problems
}

fn requested_problems(root: &Path, distro: &str, os_id: &str) -> Vec<Problem> {
    let path = root.join("docs/requested.toml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => return vec![problem("requested", format!("requested: cannot read {}: {error}", path.display()))],
    };
    let value: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => return vec![problem("requested", format!("requested: {} is not TOML: {error}", path.display()))],
    };
    let list = value
        .get("requests")
        .or_else(|| value.get("request"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if list.is_empty() {
        return vec![problem("requested", "requested: docs/requested.toml lists no requests")];
    }
    let mut problems = Vec::new();
    for entry in list {
        let state = entry.get("state").and_then(|v| v.as_str()).unwrap_or_default();
        if state != "open" {
            continue;
        }
        let systems: Vec<String> = entry
            .get("systems")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let applies = systems.iter().any(|s| s == distro || s == os_id || s == "all");
        if !applies {
            continue;
        }
        let id = entry.get("id").and_then(|v| v.as_str()).unwrap_or("unnamed");
        let what = entry.get("what").and_then(|v| v.as_str()).unwrap_or("");
        let question = entry.get("question").and_then(|v| v.as_str()).unwrap_or("");
        let extra = if question.is_empty() { String::new() } else { format!(" — question: {question}") };
        problems.push(problem(
            format!("request:{id}"),
            format!("request `{id}` is open for {distro}: {what}{extra}"),
        ));
    }
    problems
}

struct PinnedRecipe {
    name: String,
    version: String,
    github: Option<String>,
    prefix: String,
    text: String,
}

fn pinned_recipes(root: &Path) -> Vec<PinnedRecipe> {
    let dir = root.join("recipes");
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let package_re = Regex::new(r#"(?s)const PACKAGE\s*=\s*#\{\s*name:\s*"([^"]+)"(?:\s*,\s*version:\s*"([^"]+)")?"#).unwrap();
    let upstream_re = Regex::new(r#"(?s)const UPSTREAM\s*=\s*#\{\s*github:\s*"([^"]+)"(?:\s*,\s*prefix:\s*"([^"]+)")?"#).unwrap();
    let mut recipes = Vec::new();
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.extension().and_then(|e| e.to_str()) != Some("rhai") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let Some(package) = package_re.captures(&text) else { continue };
        let Some(version) = package.get(2).map(|m| m.as_str().to_string()) else { continue };
        let name = package[1].to_string();
        let (github, prefix) = upstream_re
            .captures(&text)
            .map(|c| (Some(c[1].to_string()), c.get(2).map(|m| m.as_str().to_string()).unwrap_or_default()))
            .unwrap_or((None, String::new()));
        // Versions that are dates of our own packages or distro packages are not upstream pins.
        if matches!(name.as_str(), "login-screen" | "rec-apps" | "web-console" | "backup" | "codecs" | "gxx") {
            continue;
        }
        recipes.push(PinnedRecipe { name, version, github, prefix, text });
    }
    recipes
}

fn recipe_latest(recipe: &PinnedRecipe) -> Result<String> {
    if let Some(repo) = &recipe.github {
        let tag = github_latest_tag(repo)?;
        return Ok(if recipe.prefix.is_empty() {
            tag
        } else {
            tag.strip_prefix(&recipe.prefix)
                .map(str::to_string)
                .with_context(|| format!("newest release tag `{tag}` of {repo} does not start with `{}`", recipe.prefix))?
        });
    }
    match recipe.name.as_str() {
        "claude-code" => Ok(clean_version(&curl_get("https://downloads.claude.ai/claude-code-releases/latest")?)),
        "muse" => {
            let body = curl_get("https://api.meta.ai/muse-code/channels/muse-stable")?;
            let json: Value = serde_json::from_str(&body)?;
            json["version"]
                .as_str()
                .map(str::to_string)
                .context("Meta's Muse channel answer has no version")
        }
        "go" => {
            let body = curl_get("https://go.dev/VERSION?m=text")?;
            let first = body.lines().next().unwrap_or("").trim();
            Ok(first.strip_prefix("go").unwrap_or(first).to_string())
        }
        "python" => {
            let date = github_latest_tag("astral-sh/python-build-standalone")?;
            let sums = curl_get(&format!(
                "https://github.com/astral-sh/python-build-standalone/releases/download/{date}/SHA256SUMS"
            ))?;
            let line_re = Regex::new(r"cpython-(\d+\.\d+\.\d+)\+(\d+)-x86_64-unknown-linux-gnu-install_only_stripped\.tar\.gz").unwrap();
            for line in sums.lines() {
                if let Some(c) = line_re.captures(line) {
                    return Ok(format!("{}+{}", &c[1], &c[2]));
                }
            }
            bail!("the newest python-build-standalone release ({date}) lists no linux amd64 stripped file")
        }
        "chrome" => {
            let bytes = curl_bytes("https://dl.google.com/linux/chrome/rpm/stable/x86_64/repodata/primary.xml.gz")?;
            let mut decoder = flate2::read::GzDecoder::new(&bytes[..]);
            let mut xml = String::new();
            decoder.read_to_string(&mut xml)?;
            let pkg_re = Regex::new(r"(?s)<package[^>]*>.*?</package>").unwrap();
            let ver_re = Regex::new(r#"<version\s+epoch="[^"]*"\s+ver="([^"]+)"\s+rel="([^"]+)""#).unwrap();
            for pkg in pkg_re.find_iter(&xml) {
                let block = pkg.as_str();
                if !block.contains("<name>google-chrome-stable</name>") {
                    continue;
                }
                if let Some(c) = ver_re.captures(block) {
                    return Ok(format!("{}-{}", &c[1], &c[2]));
                }
            }
            bail!("Google's primary metadata lists no google-chrome-stable package")
        }
        "antigravity" => {
            let page = curl_get("https://antigravity.google/download/")?;
            let re = Regex::new(r"antigravity-hub/([0-9]+\.[0-9]+\.[0-9]+)-[0-9]+/linux-x64/Antigravity\.tar\.gz").unwrap();
            re.captures(&page)
                .map(|c| c[1].to_string())
                .context("antigravity.google/download names no linux x64 tarball")
        }
        "onlyoffice" => {
            let pinned_re = Regex::new(r"releases/download/v([^/]+)/onlyoffice-desktopeditors").unwrap();
            let pinned = pinned_re
                .captures(&recipe.text)
                .map(|c| c[1].to_string())
                .context("onlyoffice recipe names no release tag")?;
            let _ = pinned;
            let tag = github_latest_tag("ONLYOFFICE/DesktopEditors")?;
            Ok(tag.strip_prefix('v').unwrap_or(&tag).to_string())
        }
        "spotify" => {
            let body = curl_get("https://repository.spotify.com/dists/stable/non-free/binary-amd64/Packages")?;
            let mut in_pkg = false;
            for line in body.lines() {
                if line.starts_with("Package: ") {
                    in_pkg = line.trim_start_matches("Package: ").trim() == "spotify-client";
                } else if in_pkg && line.starts_with("Version: ") {
                    let v = line.trim_start_matches("Version: ").trim();
                    return Ok(v.strip_prefix("1:").unwrap_or(v).to_string());
                }
            }
            bail!("Spotify's Packages lists no spotify-client version")
        }
        other => bail!("no way to check the newest release of pinned program `{other}`"),
    }
}

fn recipe_problems(root: &Path, distro: &str, variant: &distro_contract::Variant) -> Vec<Problem> {
    let os_id = variant.contract.identity.os_id.as_str();
    let recipes: Vec<PinnedRecipe> = pinned_recipes(root)
        .into_iter()
        .filter(|r| {
            let systems = crate::tasks::base::declared_systems(&r.text);
            systems.is_empty() || systems.iter().any(|s| s == os_id)
        })
        .collect();
    std::thread::scope(|scope| {
        let handles: Vec<_> = recipes
            .into_iter()
            .map(|recipe| {
                scope.spawn(move || {
                    match recipe_latest(&recipe) {
                        Ok(latest) if is_newer(&latest, &recipe.version) => vec![problem(
                            format!("pin:{}", recipe.name),
                            format!(
                                "program {}: pinned {}, newest stable is {}",
                                recipe.name, recipe.version, latest
                            ),
                        )],
                        Ok(_) => Vec::new(),
                        Err(error) => vec![problem(
                            format!("pin:{}", recipe.name),
                            format!("program {}: newest release could not be checked: {error:#}", recipe.name),
                        )],
                    }
                })
            })
            .collect();
        let mut problems = Vec::new();
        for handle in handles {
            problems.extend(handle.join().unwrap_or_else(|_| vec![problem("pins", "a pinned-program check panicked")]));
        }
        let _ = distro;
        problems
    })
}

fn metadata_pin_problems(root: &Path, os_id: &str) -> Vec<Problem> {
    let metadata = [
        (
            "uutils-coreutils",
            "distro/builder/os-recipes/uutils-coreutils/metadata.rhai",
            "uutils/coreutils",
            "",
        ),
        (
            "sudo-rs",
            "distro/builder/os-recipes/sudo-rs/metadata.rhai",
            "trifectatechfoundation/sudo-rs",
            "v",
        ),
    ];
    let version_re = Regex::new(r#"fn version\(\)\s*\{\s*"([^"]+)"\s*\}"#).unwrap();
    let mut results = Vec::new();
    for (name, file, repo, prefix) in metadata {
        if name == "sudo-rs" && os_id != "levitateos" && os_id != "emberos" {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(file)) else { continue };
        let Some(pinned) = version_re.captures(&text).map(|c| c[1].to_string()) else { continue };
        let result = github_latest_tag(repo).map(|tag| {
            let latest = tag.strip_prefix(prefix).unwrap_or(&tag);
            if is_newer(latest, &pinned) {
                vec![problem(
                    format!("pin:{name}"),
                    format!("program {name}: pinned {pinned}, newest stable is {latest}"),
                )]
            } else {
                Vec::new()
            }
        });
        results.push(result);
    }
    results
        .into_iter()
        .map(|r| match r {
            Ok(problems) => problems,
            Err(error) => vec![problem("pins", format!("program pin check failed: {error:#}"))],
        })
        .flatten()
        .collect()
}

fn xlibre_problems(root: &Path, os_id: &str) -> Vec<Problem> {
    if os_id != "acornos" {
        return Vec::new();
    }
    let path = root.join("distro/builder/os-recipes/xlibre.rhai");
    let Ok(text) = fs::read_to_string(&path) else { return Vec::new() };
    let version_re = Regex::new(r#"const PACKAGE\s*=\s*#\{[^}]*version:\s*"([^"]+)""#).unwrap();
    let Some(pinned) = version_re.captures(&text).map(|c| c[1].to_string()) else { return Vec::new() };
    let latest_server: Option<String> = Command::new("timeout")
        .args(["-k", "3", "25", "git", "ls-remote", "--tags", "--refs", "https://github.com/X11Libre/xserver"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let out = String::from_utf8_lossy(&o.stdout).into_owned();
            let re = Regex::new(r"refs/tags/xlibre-xserver-([0-9]+\.[0-9]+\.[0-9]+)$").unwrap();
            let best = out
                .lines()
                .filter_map(|line| re.captures(line).map(|c| c[1].to_string()))
                .fold(String::new(), |best, v| if best.is_empty() || is_newer(&v, &best) { v } else { best });
            (!best.is_empty()).then_some(best)
        });
    match latest_server {
        Some(latest) if !latest.is_empty() && is_newer(&latest, &pinned) => vec![problem(
            "pin:xlibre",
            format!("program XLibre: pinned {pinned}, newest stable is {latest}"),
        )],
        Some(_) => Vec::new(),
        None => vec![problem("pin:xlibre", "program XLibre: newest release could not be checked")],
    }
}

fn mcp_spec_problems(root: &Path) -> Vec<Problem> {
    let mcp = root.join("tools/recmcp/src/mcp.rs");
    let Ok(text) = fs::read_to_string(&mcp) else { return Vec::new() };
    let date_re = Regex::new(r"20[0-9]{2}-[0-9]{2}-[0-9]{2}").unwrap();
    let current = date_re
        .find_iter(&text)
        .map(|m| m.as_str().to_string())
        .filter(|date| date.as_str() >= "2024-11-05")
        .max();
    let Some(current) = current else { return Vec::new() };
    let page = match curl_get("https://modelcontextprotocol.io/specification/") {
        Ok(page) => page,
        Err(error) => return vec![problem("mcp-spec", format!("MCP specification: could not check the newest dated release: {error:#}"))],
    };
    let link_re = Regex::new(r"/specification/(20[0-9]{2}-[0-9]{2}-[0-9]{2})").unwrap();
    let latest = link_re.captures_iter(&page).filter_map(|c| Some(c[1].to_string())).max();
    match latest {
        Some(latest) if is_newer_date(&latest, &current) => vec![problem(
            "mcp-spec",
            format!("MCP specification: recmcp names {current}, newest dated release is {latest}"),
        )],
        Some(_) => Vec::new(),
        None => vec![problem("mcp-spec", "MCP specification: the specification site named no dated release")],
    }
}

fn is_newer_date(a: &str, b: &str) -> bool {
    a > b
}

fn collect(root: &Path, distro: &str) -> Result<(Vec<Problem>, BTreeMap<String, String>)> {
    let variant = distro_contract::load(root, distro)?;
    let os_id = variant.contract.identity.os_id.clone();
    let mut problems: Vec<Problem> = Vec::new();
    std::thread::scope(|scope| {
        let kernel = scope.spawn(|| kernel_problems(root, distro, &variant));
        let locks = scope.spawn(|| lock_problems(root, distro));
        let requested = scope.spawn(|| requested_problems(root, distro, &os_id));
        let recipes = scope.spawn(|| recipe_problems(root, distro, &variant));
        let metadata = scope.spawn(|| metadata_pin_problems(root, &os_id));
        let xlibre = scope.spawn(|| xlibre_problems(root, &os_id));
        let mcp = scope.spawn(|| mcp_spec_problems(root));
        let joined = [
            kernel.join().unwrap_or_else(|_| vec![problem("kernel", "the kernel check panicked")]),
            locks.join().unwrap_or_else(|_| vec![problem("locks", "the lock check panicked")]),
            requested.join().unwrap_or_else(|_| vec![problem("requested", "the requested list check panicked")]),
            recipes.join().unwrap_or_else(|_| vec![problem("pins", "the pinned-program check panicked")]),
            metadata.join().unwrap_or_else(|_| vec![problem("pins", "the metadata pin check panicked")]),
            xlibre.join().unwrap_or_else(|_| vec![problem("pins", "the XLibre check panicked")]),
            mcp.join().unwrap_or_else(|_| vec![problem("mcp-spec", "the MCP specification check panicked")]),
        ];
        for list in joined {
            problems.extend(list);
        }
    });
    problems.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.text.cmp(&b.text)));
    problems.dedup_by(|a, b| a.id == b.id && a.text == b.text);
    Ok((problems, lock_hashes(root, distro)))
}

fn save_stamp(root: &Path, distro: &str, problems: &[Problem], hashes: &BTreeMap<String, String>) -> Result<PathBuf> {
    let dir = root.join(STAMP_DIR);
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = stamp_path(root, distro);
    let mut text = serde_json::to_string_pretty(&Stamp {
        distro: distro.to_string(),
        checked_at: now(),
        lock_hashes: hashes.clone(),
        problems: problems.to_vec(),
    })?;
    text.push('\n');
    fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

/// `cargo xtask check latest <distro>`.
pub fn run(distro: &crate::cli::Distro) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let (problems, hashes) = collect(&root, distro.id())?;
    let path = save_stamp(&root, distro.id(), &problems, &hashes)?;
    if problems.is_empty() {
        println!(
            "{}: everything is current — kernel, package locks, pinned programs and requested items; no open request applies to it.",
            distro.id()
        );
        println!("saved: {}", path.display());
        return Ok(());
    }
    println!("{}: {} item(s) out of date or not checked:", distro.id(), problems.len());
    for p in &problems {
        println!("  [{}] {}", p.id, p.text);
    }
    println!("saved: {}", path.display());
    bail!("{} item(s) are out of date; fix them, then run `cargo xtask check latest {}` again", problems.len(), distro.id())
}

/// What `fresh::require_current` adds for one distro: the latest stamp must be recent, match
/// the locks on disk, and have an empty list (or problems waived on the owner's word).
pub fn fresh_problems(root: &Path, distro: &str, without: &[(String, String)]) -> Vec<Problem> {
    let path = stamp_path(root, distro);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => {
            return vec![problem(
                "latest",
                format!("{distro}: no latest check recorded in the last 24 hours; run `cargo xtask check latest {distro}`"),
            )];
        }
    };
    let stamp: Stamp = match serde_json::from_str(&text) {
        Ok(stamp) => stamp,
        Err(error) => return vec![problem("latest", format!("{distro}: {} cannot be read: {error}; run `cargo xtask check latest {distro}`", path.display()))],
    };
    if stamp.distro != distro {
        return vec![problem("latest", format!("{distro}: {} belongs to {}", path.display(), stamp.distro))];
    }
    let age = now().saturating_sub(stamp.checked_at);
    if age > MAX_AGE_SECS {
        return vec![problem(
            "latest",
            format!("{distro}: the latest check is {} hours old, more than 24; run `cargo xtask check latest {distro}`", age / 3600),
        )];
    }
    let current = lock_hashes(root, distro);
    if current != stamp.lock_hashes {
        return vec![problem(
            "latest",
            format!("{distro}: the package locks changed since the last latest check; run `cargo xtask check latest {distro}`"),
        )];
    }
    stamp
        .problems
        .into_iter()
        .filter(|p| {
            if let Some((id, reason)) = without.iter().find(|(id, _)| id == &p.id) {
                eprintln!("[warn] --without {id} \"{reason}\": waived: {}", p.text);
                false
            } else {
                true
            }
        })
        .collect()
}
