//! `check latest`: our own open requests, the newer RPM and apk packages (the owner, 2026-12-25)
//! and the newer programs the recipes pin (the owner, 2026-12-29), which all stop an image
//! build, then what is for information only: a newer kernel stops nothing.

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct Problem {
    pub id: String,
    pub text: String,
}

pub fn problem(id: impl Into<String>, text: impl Into<String>) -> Problem {
    Problem { id: id.into(), text: text.into() }
}

pub fn curl_get(url: &str) -> Result<String> {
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

pub fn curl_bytes(url: &str) -> Result<Vec<u8>> {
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

pub fn github_latest_tag(repo: &str) -> Result<String> {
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

pub fn lock_problems(root: &Path, distro: &str) -> Vec<Problem> {
    let out = Command::new("timeout")
        .args(["-k", "5", "100"])
        .arg(crate::util::repo::own_program())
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
        // A lock that is current is reported too, also when another one is behind.
        if text.is_empty() || text.starts_with("warning:") || text.contains(" is current with ") {
            continue;
        }
        let name = text.split(':').next().unwrap_or(text).trim();
        problems.push(problem(format!("lock:{name}"), format!("{distro} lock {text}")));
    }
    // A check that did not finish is a problem of its own, also when it named packages
    // before it failed: it cannot be waived away with them.
    if problems.is_empty() || !stderr.contains("differ from the locks") {
        let why = stderr
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty() && !line.starts_with("[step]"))
            .unwrap_or("the lock check failed");
        problems.push(problem("locks", format!("{distro} locks: {why}")));
    }
    problems.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.text.cmp(&b.text)));
    problems.dedup_by(|a, b| a.id == b.id && a.text == b.text);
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

/// The recipes of a system whose maker has a newer release, and what could not be found out.
fn recipe_problems(root: &Path, os_id: &str) -> Vec<Problem> {
    let (moves, mut problems) = super::recipe_pins::look(root, os_id);
    problems.extend(moves.iter().map(|m| problem(m.id(), format!("program {}: pinned {}, newest stable is {}", m.name, m.from, m.to))));
    problems
}

/// Whether the recipes' package pins (`.pins`) are what today's locks give.
pub fn group_problems(root: &Path, distro: &str) -> Vec<Problem> {
    let out = Command::new("timeout")
        .args(["-k", "5", "1800"])
        .arg(crate::util::repo::own_program())
        .args(["base", "groups", distro, "--check"])
        .current_dir(root)
        .stdin(Stdio::null())
        .output();
    let why = match out {
        Ok(out) if out.status.success() => return Vec::new(),
        Ok(out) => String::from_utf8_lossy(&out.stderr)
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("error: ").map(str::to_string))
            .unwrap_or_else(|| "the check of the recipes' packages failed".into()),
        Err(error) => format!("could not run the check of the recipes' packages: {error}"),
    };
    vec![problem("groups", format!("{distro} recipes: {why}"))]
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
        ("bun", "distro/builder/os-recipes/bun-toolchain.rhai", "oven-sh/bun", "bun-v"),
        ("busybox", "distro/builder/os-recipes/busybox-static.rhai", "", ""),
    ];
    let version_re = Regex::new(r#"(?:fn version\(\)\s*\{\s*|const PACKAGE = .*\bversion: )"([^"]+)""#).unwrap();
    let mut results = Vec::new();
    for (name, file, repo, prefix) in metadata {
        if name == "sudo-rs" && os_id != "levitateos" && os_id != "emberos" && os_id != "bloodloss" {
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(file)) else { continue };
        let Some(pinned) = version_re.captures(&text).map(|c| c[1].to_string()) else { continue };
        let newest = if repo.is_empty() { busybox_latest() } else { github_latest_tag(repo) };
        let result = newest.map(|tag| {
            let latest = tag.strip_prefix(prefix).unwrap_or(&tag);
            if is_newer(latest, &pinned) {
                vec![problem(
                    format!("pin:{name}"),
                    format!("program {name}: pinned {pinned}, newest release is {latest}"),
                )]
            } else {
                Vec::new()
            }
        });
        results.push(result);
    }
    results
        .into_iter()
        .flat_map(|r| match r {
            Ok(problems) => problems,
            Err(error) => vec![problem("pins", format!("program pin check failed: {error:#}"))],
        })
        .collect()
}

/// Not on GitHub: the newest archive its maker offers.
fn busybox_latest() -> Result<String> {
    // Its https is down at times. Only a version number is read here; the source itself is pinned by its SHA-256.
    let page = curl_get("https://busybox.net/downloads/").or_else(|_| curl_get("http://busybox.net/downloads/"))?;
    let archive = Regex::new(r"busybox-([0-9]+\.[0-9]+\.[0-9]+)\.tar\.bz2").unwrap();
    let versions = archive.captures_iter(&page).map(|c| c[1].to_string());
    versions.reduce(|best, v| if is_newer(&v, &best) { v } else { best }).context("busybox.net named no release")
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
    let latest = link_re.captures_iter(&page).map(|c| c[1].to_string()).max();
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

/// What is not the newest in the recipes of a system and in the programs its image pins itself,
/// and the lookups that failed. All of it stops an image build.
pub fn pin_problems(root: &Path, os_id: &str) -> Vec<Problem> {
    std::thread::scope(|scope| {
        let recipes = scope.spawn(|| recipe_problems(root, os_id));
        let metadata = scope.spawn(|| metadata_pin_problems(root, os_id));
        let xlibre = scope.spawn(|| xlibre_problems(root, os_id));
        sorted(
            [recipes, metadata, xlibre]
                .into_iter()
                .flat_map(|check| check.join().unwrap_or_else(|_| vec![problem("pins", "a pinned-program check panicked")]))
                .collect(),
        )
    })
}

/// [`pin_problems`] without the recipes: the programs an image pins in distro/builder, which only
/// a person can move.
pub fn builder_pin_problems(root: &Path, os_id: &str) -> Vec<Problem> {
    let mut found = metadata_pin_problems(root, os_id);
    found.extend(xlibre_problems(root, os_id));
    sorted(found)
}

fn sorted(mut found: Vec<Problem>) -> Vec<Problem> {
    found.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.text.cmp(&b.text)));
    found.dedup_by(|a, b| a.id == b.id && a.text == b.text);
    found
}

/// A newer kernel or MCP specification: said, but it stops nothing.
pub fn information(root: &Path, distro: &str, variant: &distro_contract::Variant) -> Vec<Problem> {
    let mut found = kernel_problems(root, distro, variant);
    found.extend(mcp_spec_problems(root));
    found
}

/// `cargo xtask check latest <distro>`. Fails when a request of ours is open or something in the
/// image or the recipes is not the newest.
pub fn run(distro: &crate::cli::Distro) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let distro = distro.id();
    let variant = distro_contract::load(&root, distro)?;
    let os_id = variant.contract.identity.os_id.as_str();
    let requests = requested_problems(&root, distro, os_id);
    let (packages, pins, newer) = std::thread::scope(|scope| {
        let packages = scope.spawn(|| lock_problems(&root, distro));
        let pins = scope.spawn(|| pin_problems(&root, os_id));
        let newer = information(&root, distro, &variant);
        (
            packages.join().unwrap_or_else(|_| vec![problem("locks", "the lock check panicked")]),
            pins.join().unwrap_or_else(|_| vec![problem("pins", "the pinned-program check panicked")]),
            newer,
        )
    });
    let print = |title: &str, none: &str, list: &[Problem]| {
        println!("{title}");
        if list.is_empty() {
            println!("  {none}");
        }
        for p in list {
            println!("  [{}] {}", p.id, p.text);
        }
        println!();
    };
    print("Open requests of ours; they stop an image build:", "none", &requests);
    print("Newer packages:", "none, every lock is current", &packages);
    print("Newer programs in the recipes and the image:", "none", &pins);
    print("For information; these stop nothing:", "nothing newer found", &newer);
    if !requests.is_empty() || !packages.is_empty() || !pins.is_empty() {
        bail!(
            "{distro}: {} open request(s) of ours, {} package problem(s) and {} program problem(s); \
             `cargo xtask build PRODUCT {distro}` moves the packages and recipes itself, `--plan` shows how",
            requests.len(),
            packages.len(),
            pins.len()
        );
    }
    Ok(())
}

/// What `fresh::require_current` adds for one distro every time: the open requests of
/// docs/requested.toml, read now, without the ones waived on the owner's word.
pub fn build_blockers(root: &Path, distro: &str, without: &[(String, String)]) -> Vec<Problem> {
    let variant = match distro_contract::load(root, distro) {
        Ok(variant) => variant,
        Err(error) => return vec![problem("requested", format!("requested: cannot load {distro}: {error:#}"))],
    };
    waive(requested_problems(root, distro, &variant.contract.identity.os_id), without)
}

/// What of one distro's packages, recipes and pinned programs is not the newest, or could not be
/// checked, without what is waived on the owner's word. True when something was waived. Only a
/// named package or program can be waived, not a check that failed.
pub fn package_blockers(root: &Path, distro: &str, without: &[(String, String)]) -> (Vec<Problem>, bool) {
    let os_id = match distro_contract::load(root, distro) {
        Ok(variant) => variant.contract.identity.os_id,
        Err(error) => return (vec![problem("locks", format!("cannot load {distro}: {error:#}"))], false),
    };
    let found: Vec<Problem> = std::thread::scope(|scope| {
        let checks = [
            scope.spawn(|| lock_problems(root, distro)),
            scope.spawn(|| group_problems(root, distro)),
            scope.spawn(|| pin_problems(root, &os_id)),
        ];
        checks.into_iter().flat_map(|c| c.join().unwrap_or_else(|_| vec![problem("locks", "a check panicked")])).collect()
    });
    let all = found.len();
    let left = waive(found, &named(without));
    let waived = left.len() < all;
    (left, waived)
}

/// The waivers of one package or program.
pub fn named(without: &[(String, String)]) -> Vec<(String, String)> {
    without.iter().filter(|(id, _)| id.starts_with("lock:") || id.starts_with("pin:")).cloned().collect()
}

/// `problems` without the ones `--without` names, each with a warning.
pub fn waive(problems: Vec<Problem>, without: &[(String, String)]) -> Vec<Problem> {
    problems
        .into_iter()
        .filter(|p| match without.iter().find(|(id, _)| id == &p.id) {
            Some((id, reason)) => {
                eprintln!("[warn] --without {id} \"{reason}\": waived: {}", p.text);
                false
            }
            None => true,
        })
        .collect()
}
