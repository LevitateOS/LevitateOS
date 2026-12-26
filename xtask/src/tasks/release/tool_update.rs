//! `release app-update DISTRO TOOL`: one of the system's own rec* tools by itself, signed inside
//! the channel file like Firefox (`app_update`). Design: docs/release-engineering.md, section 8,
//! item 8.
//!
//! The program is the archive published in `LevitateOS/prebuilt` for exactly this tree's source.
//! Systems never look there for something newer: the signed recipe names the one archive, with its
//! SHA-256. An update brings the tool's programs only (and an app's polkit policy). When the
//! files a system has beside them (services, settings, launchers, Recipe's runtime, the Qt an app
//! is built for) changed since a release it is for, it is refused: they come with a system release.
//!
//! A tool that needs a newer version of another one says so in the file `UPDATE-NEEDS` of its
//! folder, a line `NAME VERSION` each. What a release does not have itself becomes a dependency of
//! the signed recipe on the other's update, so Recipe installs both in one change or neither.
//! A tool that only comes with a release ([`WITH_RELEASE`]) has no update to depend on: every
//! release the update is for has to install it in that version already.

use anyhow::{Context, Result, bail, ensure};
use distro_contract::profile::PackageBackend;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;

use super::{remote, status, time};
use crate::cli::Distro;
use crate::tasks::base;

/// One tool. Recipe has the same names and programs (`TOOLS` in tools/recipe/src/sources.rs).
pub struct Tool {
    pub name: &'static str,
    /// Its package in the prebuilt family `tools`; None for an app of the family `desktop-apps`,
    /// which has one archive per distro.
    package: Option<&'static str>,
    /// Its submodule.
    folder: &'static str,
    /// Its own folder in the submodule, when the submodule holds several.
    part: &'static str,
    /// Where each program of the archive goes.
    programs: &'static [(&'static str, &'static str)],
    /// Paths in the submodule that decide what else a system has of the tool.
    beside: &'static [&'static str],
}

/// A desktop app that every system's base has.
macro_rules! app {
    ($name:literal, $part:literal) => {
        Tool {
            name: $name,
            package: None,
            folder: GUI,
            part: $part,
            programs: &[
                (concat!("usr/bin/", $name), concat!("usr/bin/", $name)),
                (
                    concat!("usr/share/polkit-1/actions/org.levitateos.", $part, ".policy"),
                    concat!("usr/share/polkit-1/actions/org.levitateos.", $part, ".policy"),
                ),
            ],
            beside: &[
                concat!($part, "/data/org.levitateos.", $part, ".desktop"),
                concat!("icons/org.levitateos.", $part, ".svg"),
            ],
        }
    };
}

pub const TOOLS: [Tool; 8] = [
    Tool { name: "recab", package: Some("recab"), folder: "tools/recab", part: "", programs: &[("recab", "usr/bin/recab")], beside: &["src/services", "src/package.rs"] },
    app!("recab-gui", "recab"),
    app!("updater-gui", "updater"),
    Tool {
        name: "recagent",
        package: Some("recagent"),
        folder: "tools/recagent", part: "",
        programs: &[
            ("recagent", "usr/bin/recagent"),
            ("recagent-check", "usr/libexec/recagent/recagent-check"),
            ("recagent-launcher", "usr/libexec/recagent/recagent-launcher"),
            ("recagent-start", "usr/libexec/recagent/recagent-start"),
        ],
        beside: &["dist"],
    },
    Tool { name: "recboot", package: Some("recboot"), folder: "tools/recboot", part: "", programs: &[("recboot", "usr/bin/recboot")], beside: &["dist"] },
    Tool {
        name: "recipe",
        package: Some("levitate-recipe"),
        folder: "tools/recipe", part: "",
        programs: &[("recipe", "usr/bin/recipe"), ("recipe-ginux-guard", "usr/libexec/recipe/recipe-ginux-guard")],
        beside: &["src/bin/recipe/runtime.rs", "bootstrap/ginux-build-image.json", "bootstrap/minimal-runtime.json"],
    },
    Tool { name: "recmcp", package: Some("recmcp"), folder: "tools/recmcp", part: "", programs: &[("recmcp", "usr/bin/recmcp")], beside: &["system"] },
    Tool {
        name: "recupdate",
        package: Some("recupdate"),
        folder: "tools/recupdate", part: "",
        programs: &[("recupdate", "usr/bin/recupdate")],
        beside: &["dist"],
    },
];

/// Tools an update may need but cannot bring, each with the group recipe that installs it.
const WITH_RELEASE: [(&str, &str); 1] = [("recfirewall", "firewall")];

/// What a line of [`NEEDS`] names.
enum Needed {
    Update(&'static Tool),
    Release { name: &'static str, group: &'static str },
}

const GUI: &str = "tools/gui";
const GINUX: &str = "tools/ginux";
/// Where a tool says which others it needs.
const NEEDS: &str = "UPDATE-NEEDS";
/// The inputs of an app's prebuilt that say which Qt and system libraries it is built for.
const LIBRARIES: [&str; 2] = ["apps_build_lock", "base_lock"];

impl Tool {
    /// The prebuilt it is in, as family and name.
    fn prebuilt(&self, distro: &str) -> (&'static str, String) {
        match self.package {
            Some(package) => ("tools", package.to_owned()),
            None => ("desktop-apps", distro.to_owned()),
        }
    }

    /// The licence files of its archive.
    fn notices(&self) -> &'static [&'static str] {
        match self.package {
            Some(_) => &["THIRD-PARTY-LICENSES.txt"],
            None => &[
                "usr/share/licenses/desktop-apps/LICENSE-MIT",
                "usr/share/licenses/desktop-apps/LICENSE-APACHE",
                "usr/share/licenses/desktop-apps/NOTICE",
            ],
        }
    }
}

pub fn named(name: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|tool| tool.name == name)
}

/// What the channel gets for a tool.
pub struct Update {
    pub version: String,
    pub recipe: String,
    pub url: String,
    pub sha256: String,
}

fn git(repo: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).output().context("running git")?;
    ensure!(
        out.status.success(),
        "git -C {} {} failed: {}",
        repo.display(),
        args.join(" "),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// `a` over `b`, number by number, as recupdate compares them.
pub fn newer(a: &str, b: &str) -> bool {
    let numbers = |version: &str| -> Vec<u64> {
        version.split(|c: char| !c.is_ascii_digit()).filter_map(|part| part.parse().ok()).collect()
    };
    numbers(a) > numbers(b)
}

/// The version a tool's Cargo.toml `own` gives it, or the workspace's at `commit` when it takes that one.
fn cargo_version(root: &Path, own: &toml::Value, commit: &str) -> Result<String> {
    if let Some(version) = own["package"]["version"].as_str() {
        return Ok(version.to_owned());
    }
    let workspace = cargo_toml(root, commit, "")?;
    workspace["workspace"]["package"]["version"].as_str().map(str::to_owned).context("the workspace has no version")
}

fn cargo_toml(repo: &Path, commit: &str, folder: &str) -> Result<toml::Value> {
    toml::from_str(&git(repo, &["show", &format!("{commit}:{folder}Cargo.toml")])?).context("reading Cargo.toml")
}

/// The version of `tool` in the source of the superproject's `commit`, whose submodule is at
/// `module`: its Cargo.toml's, or the workspace's when it takes that one.
///
/// The apps have no version of their own: theirs is the time of the last commit that changed them.
fn version_at(root: &Path, tool: &Tool, commit: &str, module: &str) -> Result<String> {
    if tool.package.is_none() {
        let time = git(
            &root.join(tool.folder),
            &["log", "-1", "--format=%ct", module, "--", tool.part, "kit", "icons", "CMakeLists.txt"],
        )?;
        let time = time::format(time.parse().with_context(|| format!("no commit of {} changed {}", tool.folder, tool.part))?);
        return Ok(time[..16].replace(['-', 'T', ':'], "."));
    }
    cargo_version(root, &cargo_toml(&root.join(tool.folder), module, "")?, commit)
}

/// The version of `tool` this tree's commits have.
pub fn version_here(root: &Path, tool: &Tool) -> Result<String> {
    version_at(root, tool, "HEAD", "HEAD")
}

fn commit<'a>(value: &'a Value, what: &str) -> Result<&'a str> {
    value
        .as_str()
        .filter(|c| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .with_context(|| format!("the release names no commit of {what}"))
}

fn fetch_manifest(place: &str) -> Result<Option<distro_builder::prebuilt::Manifest>> {
    let bytes = remote::fetch_url(&format!("{place}/prebuilt.json"))?;
    bytes.map(|bytes| serde_json::from_slice(&bytes).with_context(|| format!("{place}/prebuilt.json"))).transpose()
}

/// The prebuilt of the desktop apps the release `manifest` is of came with, by its rec-apps recipe.
fn released_apps(root: &Path, manifest: &Value, distro: &str) -> Result<distro_builder::prebuilt::Manifest> {
    let revision = commit(&manifest["recipes"]["revision"], "its recipes")?;
    let recipe = git(&root.join("recipes"), &["show", &format!("{revision}:rec-apps.rhai")])?;
    let end = format!("/desktop-apps-{distro}.tar.gz");
    let place = recipe
        .split('"')
        .find_map(|word| word.strip_suffix(&end).filter(|word| word.starts_with("https://")))
        .with_context(|| format!("the release's rec-apps.rhai names no archive for {distro}"))?;
    fetch_manifest(place)?.with_context(|| format!("{place}/prebuilt.json is gone"))
}

/// The version of `name` the release `manifest` is of installs: its source's, when its `group`
/// recipe takes the archive. The source alone can have a tool that nothing installs yet.
fn installed_by(root: &Path, name: &str, group: &str, manifest: &Value) -> Result<Option<String>> {
    let recipes = root.join("recipes");
    let revision = commit(&manifest["recipes"]["revision"], "its recipes")?;
    let file = format!("{group}.rhai");
    let archive = format!("/tools-{name}.tar.gz\"");
    if git(&recipes, &["ls-tree", "--name-only", revision, "--", &file])?.is_empty()
        || !git(&recipes, &["show", &format!("{revision}:{file}")])?.contains(&archive)
    {
        return Ok(None);
    }
    let source = commit(&manifest["source"]["commit"], "its source")?;
    let own = cargo_toml(root, source, &format!("tools/{name}/"))?;
    cargo_version(root, &own, source).map(Some)
}

/// What `tool` needs a newer version of, as [`NEEDS`] says.
fn needs(root: &Path, tool: &Tool) -> Result<Vec<(Needed, String)>> {
    let file = root.join(tool.folder).join(tool.part).join(NEEDS);
    if !file.exists() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&file)?;
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let mut words = line.split_whitespace();
            let (Some(name), Some(version), None) = (words.next(), words.next(), words.next()) else {
                bail!("{}: not a line `NAME VERSION`: {line}", file.display());
            };
            let update = named(name).filter(|other| other.name != tool.name).map(Needed::Update);
            let release = WITH_RELEASE.iter().find(|(with, _)| *with == name);
            let needed = update.or_else(|| release.map(|&(name, group)| Needed::Release { name, group }));
            let needed = needed.with_context(|| format!("{}: {name} is not another rec* tool", file.display()))?;
            Ok((needed, version.to_owned()))
        })
        .collect()
}

/// The tools whose update `tool`'s must bring along on `releases`, oldest first. What only comes
/// with a release has to be in each of them.
fn dependencies(root: &Path, tool: &Tool, current: &Value, releases: &[(u64, Value)]) -> Result<Vec<&'static str>> {
    let (from, oldest) = releases.first().context("no release to check")?;
    let os = current["os"].as_str().context("the channel names no OS")?;
    let mut needed = needs(root, tool)?;
    // What no update can bring is said first, before another tool's update is asked for.
    needed.sort_by_key(|(needed, _)| matches!(needed, Needed::Update(_)));
    let mut found = Vec::new();
    for (needed, version) in needed {
        let other = match needed {
            Needed::Update(other) => other,
            Needed::Release { name, group } => {
                let mut lacking = None;
                for (release, manifest) in releases {
                    let has = installed_by(root, name, group, manifest)?;
                    if has.as_deref().is_none_or(|has| newer(&version, has)) {
                        lacking = Some((*release, has));
                    }
                }
                let Some((release, has)) = lacking else { continue };
                let has = has.map_or_else(|| "does not have it".to_owned(), |has| format!("has {has}"));
                let way = if releases.last().is_some_and(|(newest, _)| release < *newest) {
                    format!("this update can only go to the releases from {os}-{} on: pass --from-serial {0}", release + 1)
                } else {
                    format!("this update can only go to releases from the first one that has it on, and {os}-{release} is the newest")
                };
                bail!(
                    "{} needs {name} {version}, which only comes with a system release, and {os}-{release} {has}; {way}",
                    tool.name
                );
            }
        };
        let source = &oldest["source"];
        let released = version_at(
            root,
            other,
            commit(&source["commit"], "its source")?,
            commit(&source["submodules"][other.folder], other.folder)?,
        )?;
        if !newer(&version, &released) {
            continue;
        }
        let apps = current["app_updates"]["apps"].as_array();
        let update = apps.into_iter().flatten().find(|app| app["name"].as_str() == Some(other.name));
        let there = update.is_some_and(|app| {
            app["app_version"].as_str().is_some_and(|has| !newer(&version, has))
                && app["min_serial"].as_u64().is_some_and(|min| min <= *from)
        });
        ensure!(
            there,
            "{} needs {} {version}, and release {from} has {released}: publish the update of {} for the releases from {from} on first",
            tool.name,
            other.name,
            other.name
        );
        found.push(other.name);
    }
    Ok(found)
}

/// What changed beside the tool's programs since the release `manifest` is of.
fn changed_beside(root: &Path, tool: &Tool, manifest: &Value) -> Result<Vec<String>> {
    let modules = &manifest["source"]["submodules"];
    let then = commit(&modules[tool.folder], tool.folder)?;
    let mut changed = Vec::new();
    if !tool.beside.is_empty() {
        let mut args = vec!["diff", "--name-only", then, "HEAD", "--"];
        args.extend(tool.beside);
        // A file that moved away counts as well.
        args.insert(1, "--no-renames");
        let files = git(&root.join(tool.folder), &args)?;
        changed.extend(files.lines().map(|file| format!("{}/{file}", tool.folder)));
    }
    Ok(changed)
}

/// Whether the release `manifest` is of has another Ginux than this tree, which Recipe runs.
fn other_ginux(root: &Path, tool: &Tool, manifest: &Value) -> Result<bool> {
    Ok(tool.name == "recipe"
        && commit(&manifest["source"]["submodules"][GINUX], GINUX)? != git(&root.join(GINUX), &["rev-parse", "HEAD"])?)
}

/// Find and check the tool's archive and write its recipe. `now` is the version systems have from
/// an earlier update; `from` the oldest release it is for.
pub fn prepare(
    root: &Path,
    distro: &Distro,
    tool: &Tool,
    current: &Value,
    now: Option<&str>,
    from: u64,
    ginux_checked: bool,
) -> Result<Update> {
    let folder = root.join(tool.folder);
    let dirty = git(&folder, &["status", "--porcelain"])?;
    ensure!(dirty.is_empty(), "{} has uncommitted changes:\n{dirty}", tool.folder);
    let source = &current["source"];
    let released = version_at(
        root,
        tool,
        commit(&source["commit"], "its source")?,
        commit(&source["submodules"][tool.folder], tool.folder)?,
    )?;
    let have = now.unwrap_or(&released);
    let version = version_here(root, tool)?;
    ensure!(
        newer(&version, have),
        "{} is {version} here, and systems have {have}; give it a higher version in {}/Cargo.toml",
        tool.name,
        tool.folder
    );

    let os = current["os"].as_str().context("the channel names no OS")?;
    let serial = current["serial"].as_u64().context("the channel has no serial")?;
    ensure!((1..=serial).contains(&from), "--from-serial {from}: the published release is {serial}");
    let releases: Vec<(u64, Value)> = (from..=serial)
        .map(|release| Ok((release, if release == serial { current.clone() } else { status::release_asset(os, release)? })))
        .collect::<Result<_>>()?;
    let deps = dependencies(root, tool, current, &releases)?;
    for (release, manifest) in &releases {
        if other_ginux(root, tool, manifest)? {
            let text = format!("{os}-{release} has another Ginux than this tree, and Recipe runs the one the release has");
            ensure!(
                ginux_checked,
                "{text}; publish it with a system release, or try it with that Ginux and pass --works-with-release-ginux"
            );
            eprintln!("[warn] {text}");
        }
        let changed = changed_beside(root, tool, manifest)?;
        ensure!(
            changed.is_empty(),
            "{} {version} needs a system release: more than its programs changed since {os}-{release}, and an update brings only those\n  {}",
            tool.name,
            changed.join("\n  ")
        );
    }

    let (family, package) = tool.prebuilt(distro.id());
    let command = distro_builder::cli::Command::PrebuiltKey { family: family.into(), name: package.clone(), distro: None };
    let text = crate::util::distro_builder::run_capture(root, &command)?;
    let key = text
        .split_whitespace()
        .rfind(|word| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("distro-builder prebuilt key printed no key")?
        .to_owned();
    let place = format!("https://github.com/{}/releases/download/{family}-{}", distro_builder::prebuilt::repository()?, &key[..16]);
    let manifest = fetch_manifest(&place)?.with_context(|| {
        format!(
            "{} {version} is not in LevitateOS/prebuilt; run cargo xtask prebuilt build {family} {package} and cargo xtask prebuilt publish {family} {package}",
            tool.name
        )
    })?;
    ensure!(
        manifest.key == key && manifest.name == package,
        "{place}/prebuilt.json is of {} {}, not of {package} {key}",
        manifest.name,
        manifest.key
    );
    if tool.package.is_none() {
        for (release, then) in &releases {
            let theirs = released_apps(root, then, distro.id())?;
            ensure!(
                LIBRARIES.iter().all(|input| manifest.inputs.contains_key(*input) && manifest.inputs.get(*input) == theirs.inputs.get(*input)),
                "{} {version} needs a system release: it is built for other libraries (Qt) than {os}-{release} has",
                tool.name
            );
        }
    }
    let archive = manifest.archive.context("prebuilt.json names no archive")?;
    ensure!(
        archive.sha256.len() == 64
            && archive.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && archive.name == format!("{family}-{package}.tar.gz"),
        "prebuilt.json names the archive {:?}",
        archive.name
    );
    let url = format!("{place}/{}", archive.name);
    let work = tempfile::tempdir()?;
    let file = work.path().join("archive.tar.gz");
    base::curl(&url, &file)?;
    let found = base::sha256_file(&file)?;
    ensure!(found == archive.sha256, "{url} has the SHA-256 {found}, not {}", archive.sha256);
    let files: Vec<&str> = tool.programs.iter().map(|(file, _)| *file).chain(tool.notices().iter().copied()).collect();
    let unpacked = work.path().join("unpacked");
    fs::create_dir(&unpacked)?;
    // The apps' archives name their files ./usr/..., the tools' without the dot.
    let status = Command::new("tar").arg("-xzf").arg(&file).arg("-C").arg(&unpacked).status().context("running tar")?;
    ensure!(status.success(), "{url} cannot be unpacked");
    let missing: Vec<&str> = files.iter().copied().filter(|name| !unpacked.join(name).is_file()).collect();
    ensure!(missing.is_empty(), "{url} does not hold {}", missing.join(", "));
    if tool.package.is_some() {
        let out = Command::new(unpacked.join(tool.name)).arg("--version").output().context("running the program")?;
        let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        ensure!(
            out.status.success() && said.split_whitespace().nth(1) == Some(version.as_str()),
            "the published {} says {said:?}, not version {version}",
            tool.name
        );
    }

    let backend = distro_contract::load(root, distro.id())?.contract.profile.packages;
    let recipe = recipe(tool, &version, os, backend, &url, &archive.sha256, archive.bytes, &deps);
    let written = work.path().join(format!("{}.rhai", tool.name));
    fs::write(&written, &recipe)?;
    // The other updates it depends on, which a system keeps beside it.
    for app in current["app_updates"]["apps"].as_array().into_iter().flatten() {
        for file in app["files"].as_array().into_iter().flatten() {
            if let (Some(path), Some(text)) = (file["path"].as_str(), file["text"].as_str())
                && deps.iter().any(|dep| path == format!("{dep}.rhai"))
            {
                fs::write(work.path().join(path), text)?;
            }
        }
    }
    let bin = crate::util::repo::cargo_bin(root, "levitate-recipe", "recipe")?;
    let out = Command::new(bin)
        .arg("info")
        .arg(&written)
        .env_remove("GINUX_BIN")
        .env_remove("GINUX_ROOT")
        .env_remove("RECIPE_WORKER_BIN")
        .output()
        .context("running recipe info")?;
    ensure!(out.status.success(), "Recipe does not read the recipe: {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(Update { version, recipe, url, sha256: archive.sha256 })
}

/// The recipe that puts the programs of the archive in their places.
#[allow(clippy::too_many_arguments)]
fn recipe(
    tool: &Tool,
    version: &str,
    os: &str,
    backend: PackageBackend,
    url: &str,
    sha256: &str,
    bytes: u64,
    deps: &[&str],
) -> String {
    let libc = match backend {
        PackageBackend::Rpm => "glibc",
        PackageBackend::Apk => "musl",
    };
    let name = tool.name;
    let mut placed: String = tool
        .programs
        .iter()
        .map(|(file, path)| {
            let mode = if path.ends_with(".policy") { "0o644" } else { "0o755" };
            format!("    [\"{file}\", \"{path}\", {mode}],\n")
        })
        .collect();
    for notice in tool.notices() {
        let file = notice.rsplit('/').next().unwrap_or(notice);
        placed.push_str(&format!("    [\"{notice}\", \"usr/share/licenses/{name}/{file}\", 0o644],\n"));
    }
    let deps = deps.iter().map(|dep| format!("\"{dep}\"")).collect::<Vec<_>>().join(", ");
    let homepage = tool.folder.rsplit('/').next().filter(|_| tool.package.is_some()).unwrap_or("desktop-apps");
    // Room for the redirects of the download.
    let budget = bytes + 1024 * 1024;
    format!(
        r#"const RECIPE_API = 1;
// {name} by itself, between two system releases (`cargo xtask release app-update`, {date}).
const NEEDS = #{{
    outputs: #{{ system: "directory" }},
    network: ["github.com:443", "release-assets.githubusercontent.com:443", "objects.githubusercontent.com:443"],
    network_max_bytes: {budget},
    timeout_secs: 1800,
}};
const ABOUT = #{{
    kind: "system",
    category: "utilities",
    libc: ["{libc}"],
    systems: ["{os}"],
    details: "{name}, a tool of the system itself, newer than the one this release came with.",
    homepage: "https://github.com/LevitateOS/{homepage}",
    license: "MIT OR Apache-2.0",
    steps: #{{
        download: "Downloads the archive the signed update names and checks its SHA-256.",
        build: "Unpacks it.",
        install: "Replaces the programs of {name} in the system.",
    }},
    keeps: [],
}};
const PACKAGE = #{{ name: "{name}", version: "{version}", description: "{name}, a tool of the system" }};
let deps = [{deps}];
const SOURCES = #{{
    {libc}: #{{
        url: "{url}",
        sha256: "{sha256}",
        strip: false,
        libc: "{libc}",
    }},
}};
const PLACED = [
{placed}];
fn build(src, out) {{
    for file in PLACED {{
        let from = join_path(src.{libc}, file[0]);
        if !is_file(from) {{ throw "the archive lacks " + file[0]; }}
        let dest = join_path(out, file[1]);
        mkdir(dirname(dest));
        copy_file(from, dest);
        target_mode(out, file[1], file[2]);
    }}
}}
"#,
        date = &time::format(time::now())[..10]
    )
}

/// `publish`'s step: a new release has no older tool than a signed update already brought.
pub fn publish_gate(root: &Path, tool: &Tool, updated: &str) -> Result<()> {
    let ours = version_here(root, tool)?;
    if newer(updated, &ours) {
        bail!(
            "this release has {} {ours}, and systems already have the signed update {updated}; a release must not bring an older tool",
            tool.name
        );
    }
    Ok(())
}
