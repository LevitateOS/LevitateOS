//! `release app-update DISTRO GROUP`: one of our own programs that is a group of the release and not
//! a file of its base, signed inside the channel file. Design: docs/release-engineering.md,
//! section 8, item 9.
//!
//! The update is the group's whole recipe, as Firefox's is: this tree's, with the archive published
//! for exactly this tree's source, and the distribution packages the release pins. The package
//! keeps its name, so it owns its files before and after, `remove` takes all of them, a computer
//! without the group is offered nothing, and the next release's recipe replaces it.
//!
//! Whether it fits a release is not guessed from the text: Recipe makes both trees, the release's
//! and the update's, and what differs between them decides.

use anyhow::{Context, Result, ensure};
use distro_contract::profile::PackageBackend;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::tool_update::{self, Case, Published, Said, Update};
use super::{app_update, time};
use crate::cli::Distro;
use crate::tasks::{base, groups};

/// One of our programs that is a group. recupdate and Recipe have the same names.
pub struct Group {
    pub name: &'static str,
    /// What it is a group for, as people know it.
    pub program: &'static str,
    folder: &'static str,
    /// Its own folders there, when the folder holds other programs too.
    parts: &'static [&'static str],
    /// The family of its prebuilt, and the package; None for one archive per distro.
    family: &'static str,
    package: Option<&'static str>,
}

pub const GROUPS: [Group; 4] = [
    Group { name: "firewall", program: "recfirewall", folder: "tools/recfirewall", parts: &[""], family: "tools", package: Some("recfirewall") },
    Group { name: "login-screen", program: "reclogin", folder: "tools/reclogin", parts: &[""], family: "login-screen", package: None },
    Group { name: "rec-apps", program: "recipe-gui and disk-gui", folder: tool_update::GUI, parts: &["recipe", "disk"], family: "desktop-apps", package: None },
    Group { name: "web-console", program: "recweb", folder: "tools/recweb", parts: &[""], family: "tools", package: Some("recweb") },
];

/// A group by its name, or by that of its program.
pub fn named(name: &str) -> Option<&'static Group> {
    GROUPS.iter().find(|group| group.name == name || group.program.split(" and ").any(|program| program == name))
}

/// A group's recipe and pins as a release has them.
struct Released {
    recipe: String,
    pins: Option<String>,
}

impl Group {
    fn version_here(&self, root: &Path) -> Result<String> {
        tool_update::program_version(root, self.folder, self.parts, None)
    }

    fn package(&self, distro: &Distro) -> String {
        self.package.unwrap_or(distro.id()).to_owned()
    }

    fn released(&self, root: &Path, manifest: &Value) -> Result<Option<Released>> {
        let recipes = root.join("recipes");
        let revision = tool_update::commit(&manifest["recipes"]["revision"], "its recipes")?;
        let file = |kind: &str| -> Result<Option<String>> {
            let file = format!("{}.{kind}", self.name);
            if tool_update::git(&recipes, &["ls-tree", "--name-only", revision, "--", &file])?.is_empty() {
                return Ok(None);
            }
            tool_update::git(&recipes, &["show", &format!("{revision}:{file}")]).map(|text| Some(text + "\n"))
        };
        Ok(match file("rhai")? {
            Some(recipe) => Some(Released { recipe, pins: file("pins")? }),
            None => None,
        })
    }
}

/// The recipe without the lines that are only a comment.
fn code(recipe: &str) -> String {
    recipe.lines().filter(|line| !line.trim_start().starts_with("//")).map(|line| format!("{line}\n")).collect()
}

/// The address and SHA-256 of the archive whose address ends with `end`, as the recipe names them.
pub fn archive_of<'a>(recipe: &'a str, end: &str) -> Option<(&'a str, &'a str)> {
    let mut rest = recipe;
    while let Some((_, after)) = rest.split_once("url: \"") {
        let (url, after) = after.split_once('"')?;
        if url.ends_with(end) {
            return Some((url, after.split_once("sha256: \"")?.1.split('"').next()?));
        }
        rest = after;
    }
    None
}

/// The text of `const NAME = #{ ... };`, as it stands.
fn table<'a>(code: &'a str, name: &str) -> &'a str {
    let start = format!("const {name} = ");
    code.split_once(&start).and_then(|(_, rest)| rest.split_once("\n};")).map_or("", |(text, _)| text)
}

/// The version of the group's package: the one of its pins, or in its recipe.
fn package_version(recipe: &str, pins: Option<&str>) -> Option<String> {
    match pins {
        Some(pins) => pins.lines().find_map(|line| line.strip_prefix("version ")).map(str::to_owned),
        None => recipe.split_once("const PACKAGE = ")?.1.split_once("version: \"")?.1.split('"').next().map(str::to_owned),
    }
}

/// What this group's update brings on the releases from `from` on, checked against each of them.
pub fn prepare(root: &Path, distro: &Distro, group: &Group, current: &Value, from: u64, said: &Said<'_>) -> Result<Update> {
    ensure!(said.left_out.is_empty() && !said.ginux_checked, "--leave-out and --works-with-release-ginux are not for {}", group.name);
    let os = current["os"].as_str().context("the channel names no OS")?;
    let version = group.version_here(root)?;
    let releases = tool_update::releases(current, from)?;
    let package = group.package(distro);
    let end = format!("/{}-{package}.tar.gz", group.family);

    // First what a release has of it: without it, the program is new there.
    let mut then = Vec::new();
    for (release, manifest) in &releases {
        let has = group.released(root, manifest)?;
        let Some(has) = has.filter(|has| archive_of(&has.recipe, &end).is_some()) else {
            let what = format!("{os}-{release} does not have {}; it can be updated by itself from the first release that has it on", group.program);
            return Err(tool_update::needs_release(group.program, &version, Case::Part, &[what]));
        };
        then.push((format!("{os}-{release}"), has));
    }
    let app = app_update::updates_of(current).into_iter().find(|app| app["name"] == group.name);
    let released = tool_update::program_version(root, group.folder, group.parts, Some(current))?;
    let have = app.and_then(|app| app["app_version"].as_str()).unwrap_or(&released);
    tool_update::newer_here(root, group.program, group.folder, &version, have)?;

    let ours = code(&fs::read_to_string(root.join("recipes").join(format!("{}.rhai", group.name)))?);
    let backend = distro_contract::load(root, distro.id())?.contract.profile.packages;
    let (_, newest) = then.last().context("no release to check")?;
    for (release, has) in &then {
        same_packages(group, &version, release, &ours, has, newest)?;
    }

    let work = tempfile::tempdir()?;
    let archive = tool_update::published(root, group.program, &version, group.family, &package, work.path())?;
    if group.package.is_some() {
        tool_update::says_version(&archive.files.join(group.program), &version)?;
    } else {
        for ((release, has), (_, manifest)) in then.iter().zip(&releases) {
            let (url, _) = archive_of(&has.recipe, &end).context("the release names no archive")?;
            let place = url.strip_suffix(&end).unwrap_or(url);
            let theirs = tool_update::fetch_manifest(place)?.with_context(|| format!("{place}/prebuilt.json is gone"))?;
            tool_update::same_libraries(root, distro, group.program, &version, &archive.manifest, &theirs, release, manifest)?;
        }
    }

    let before = match app {
        Some(app) => app["version"].as_str().map(str::to_owned).or_else(|| {
            package_version("", app_update::text_of(current, group.name, "pins"))
        }),
        None => package_version(&newest.recipe, newest.pins.as_deref()),
    }
    .with_context(|| format!("no version of {} is known", group.name))?;
    let dated = app_update::dated_version(&before, &time::format(time::now())[..10]);
    let at: Vec<PathBuf> = group.parts.iter().map(|part| Path::new(group.folder).join(part)).collect();
    let deps = tool_update::dependencies(root, group.name, &at, current, &releases[0], true)?;
    let recipe = written(group, &ours, &archive, &end, &dated, newest.pins.is_some(), &deps)?;
    let pins = newest.pins.as_deref().map(|pins| {
        let line = |line: &str| match line.starts_with("version ") {
            true => format!("version {dated}\n"),
            false => format!("{line}\n"),
        };
        pins.lines().map(line).collect::<String>()
    });

    let system = work.path().join("system");
    let id = distro_contract::load(root, distro.id())?.contract.identity.os_id;
    pretend(&system, &id, backend)?;
    let new = tree(root, group, &system, &recipe, pins.as_deref(), &work.path().join("update"))?;
    for (release, has) in &then {
        let old = tree(root, group, &system, &has.recipe, has.pins.as_deref(), &work.path().join(release))?;
        fits(group, &version, release, &old, &new)?;
    }
    Ok(Update {
        version,
        package: pins.is_none().then_some(dated),
        recipe,
        pins,
        url: archive.url,
        sha256: archive.sha256,
        more: true,
    })
}

/// The groups and distribution packages under the program are those of the release.
fn same_packages(group: &Group, version: &str, release: &str, ours: &str, has: &Released, newest: &Released) -> Result<()> {
    let theirs = code(&has.recipe);
    let deps = |text: &str| groups::literal_list(text, "let deps = [").unwrap_or_default();
    let mut what = Vec::new();
    if deps(ours) != deps(&theirs) {
        what.push(format!("it needs the groups {:?}, and in {release} {:?}", deps(ours), deps(&theirs)));
    }
    if table(ours, "PACKAGES") != table(&theirs, "PACKAGES") {
        what.push(format!("it takes other packages of the distribution than in {release}"));
    }
    let pinned = |pins: &Option<String>| -> Vec<String> {
        let lines = pins.as_deref().unwrap_or("").lines();
        lines.filter(|line| !line.starts_with('#') && !line.starts_with("version ")).map(str::to_owned).collect()
    };
    if pinned(&has.pins) != pinned(&newest.pins) {
        what.push(format!("the newest release pins other packages than {release}; give a later --from-serial"));
    }
    if !what.is_empty() {
        return Err(tool_update::needs_release(group.program, version, Case::Distribution, &what));
    }
    if table(ours, "ACCOUNTS") != table(&theirs, "ACCOUNTS") {
        let what = format!("it has other accounts than in {release}");
        return Err(tool_update::needs_release(group.program, version, Case::Part, &[what]));
    }
    Ok(())
}

/// This tree's recipe with the archive, the version and the tools it needs.
fn written(group: &Group, ours: &str, archive: &Published, end: &str, dated: &str, pinned: bool, deps: &[&str]) -> Result<String> {
    let (url, sha256) = archive_of(ours, end).with_context(|| format!("recipes/{}.rhai names no archive {end}", group.name))?;
    let mut recipe = ours.replacen(url, &archive.url, 1).replacen(sha256, &archive.sha256, 1);
    if !pinned {
        let version = package_version(ours, None).with_context(|| format!("recipes/{}.rhai has no version", group.name))?;
        recipe = recipe.replacen(&format!("version: \"{version}\""), &format!("version: \"{dated}\""), 1);
    }
    if !deps.is_empty() {
        let list = groups::literal_list(ours, "let deps = [").context("the recipe has no deps")?;
        let all: Vec<String> = list.iter().map(String::as_str).chain(deps.iter().copied()).map(|dep| format!("\"{dep}\"")).collect();
        recipe = with_deps(&recipe, &all.join(", "))?;
    }
    let today = &time::format(time::now())[..10];
    Ok(format!("// {} by itself, between two system releases (`cargo xtask release app-update`, {today}).\n{recipe}", group.name))
}

fn with_deps(recipe: &str, deps: &str) -> Result<String> {
    let (start, rest) = recipe.split_once("let deps = [").context("the recipe has no deps")?;
    let (_, end) = rest.split_once(']').context("the recipe's deps do not end")?;
    Ok(format!("{start}let deps = [{deps}]{end}"))
}

/// A folder that Recipe takes for the root of this OS: its name and its loader.
fn pretend(system: &Path, id: &str, backend: PackageBackend) -> Result<()> {
    let loader = match backend {
        PackageBackend::Rpm => "lib64/ld-linux-x86-64.so.2",
        PackageBackend::Apk => "lib/ld-musl-x86_64.so.1",
    };
    for (path, text) in [("etc/os-release", format!("ID={id}\n")), (loader, String::new())] {
        let path = system.join(path);
        fs::create_dir_all(path.parent().context("no folder")?)?;
        fs::write(path, text)?;
    }
    Ok(())
}

/// What Recipe makes of `recipe` on the OS at `system`: every path but folders, with its mode and
/// its SHA-256 or where it links to.
fn tree(root: &Path, group: &Group, system: &Path, recipe: &str, pins: Option<&str>, work: &Path) -> Result<BTreeMap<String, String>> {
    let folder = work.join("recipes");
    fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{}.rhai", group.name));
    // The groups below it add nothing to its own tree.
    fs::write(&file, with_deps(recipe, "")?)?;
    if let Some(pins) = pins {
        fs::write(folder.join(format!("{}.pins", group.name)), pins)?;
    }
    let result = work.join("result.json");
    let out = tool_update::recipe_command(root)?
        .arg("install")
        .arg(&file)
        .args(["--no-activate", "--json", "--state-dir"])
        .arg(work.join("state"))
        .arg("--build-dir")
        .arg(work.join("build"))
        .arg("--json-output")
        .arg(&result)
        .env("RECIPE_HOST_LIBC_ROOT", system)
        .output()
        .context("running recipe install")?;
    ensure!(out.status.success(), "Recipe cannot make {}: {}", group.name, String::from_utf8_lossy(&out.stderr).trim());
    let made: Value = serde_json::from_slice(&fs::read(&result)?)?;
    let made = made["outputs"]["system"].as_str().context("the recipe made no system tree")?;
    let mut found = BTreeMap::new();
    list(Path::new(made), Path::new(made), &mut found)?;
    ensure!(!found.is_empty(), "the recipe made an empty system tree");
    Ok(found)
}

fn list(top: &Path, folder: &Path, found: &mut BTreeMap<String, String>) -> Result<()> {
    for entry in fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))? {
        let path = entry?.path();
        let kind = fs::symlink_metadata(&path)?;
        if kind.is_dir() {
            list(top, &path, found)?;
            continue;
        }
        let what = match kind.is_symlink() {
            true => format!("link {}", fs::read_link(&path)?.display()),
            false => format!("{:o} {}", kind.permissions().mode() & 0o7777, base::sha256_file(&path)?),
        };
        found.insert(path.strip_prefix(top)?.to_string_lossy().into_owned(), what);
    }
    Ok(())
}

/// Refuses an update whose tree differs from the release's in more than the program's own files.
fn fits(group: &Group, version: &str, release: &str, old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> Result<()> {
    let mut what = Vec::new();
    let mut brought = Vec::new();
    for path in old.keys().chain(new.keys().filter(|path| !old.contains_key(*path))) {
        let (then, now) = (old.get(path), new.get(path));
        if then == now {
            continue;
        }
        let change = match (then, now) {
            (None, _) => "is new since",
            (_, None) => "is gone since",
            _ => "changed since",
        };
        let starts = path.split('/').any(|part| part.ends_with(".wants") || part.ends_with(".requires") || part == "runlevels");
        if starts {
            what.push(format!("/{path} {change} {release}: it decides what starts with the computer"));
        } else if path.starts_with("etc/") {
            what.push(format!("/{path} {change} {release}: what is under /etc is for people to edit"));
        } else if path.starts_with("usr/lib/sysusers.d/") {
            what.push(format!("/{path} {change} {release}: it makes the accounts of the system"));
        } else {
            brought.push(format!("/{path} {change} {release}"));
        }
    }
    if !what.is_empty() {
        return Err(tool_update::needs_release(group.program, version, Case::Part, &what));
    }
    eprintln!("[info] {}", brought.join("\n[info] "));
    Ok(())
}

/// `publish`'s step: a new release has no older program than a signed update already brought.
pub fn publish_gate(root: &Path, group: &Group, updated: &str) -> Result<()> {
    let ours = group.version_here(root)?;
    ensure!(
        !tool_update::newer(updated, &ours),
        "this release has {} {ours}, and systems already have the signed update {updated}; a release must not bring an older one",
        group.program
    );
    Ok(())
}
