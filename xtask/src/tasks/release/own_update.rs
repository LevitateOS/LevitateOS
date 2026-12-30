//! What `release app-update` publishes of one program: its recipe, the archive that recipe names,
//! and whether it fits the releases it is for. Design: docs/release-engineering.md, sections 8
//! and 10, and docs/own-programs-as-packages.md, section 5.
//!
//! The recipe is the program's own, filled in (`distro_builder::own_programs`), or for a program
//! that is a group this tree's recipe of it with the archive published for this tree's source and
//! the distribution packages the release pins. An app and a group with a window take the archive
//! of the desktop apps in `LevitateOS/prebuilt`.
//!
//! Whether it fits is not guessed from the text: Recipe makes the package of each release, that of
//! the update before and the new one, and what differs between them decides ([`compare`]).
//!
//! A program that needs a newer version of another one says so in the file `UPDATE-NEEDS` of its
//! folder, a line `NAME VERSION` each. What the oldest release does not have becomes a dependency
//! of the signed recipe, so Recipe installs both in one change or neither. It can name programs
//! that every system has only: a dependency would install any other one.

use anyhow::{Context, Result, bail, ensure};
use distro_builder::own_programs;
use distro_contract::Variant;
use distro_contract::profile::PackageBackend;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::app_update::dated_version;
use super::programs::List;
use super::{remote, status, time};
use crate::cli::Distro;
use crate::tasks::{base, groups};

const GUI: &str = "tools/gui";
const BUILDER: &str = "distro/builder";
/// Where a program says which others it needs.
const NEEDS: &str = "UPDATE-NEEDS";
/// The inputs of an app's prebuilt that say which Qt and system libraries it is built for.
const LIBRARIES: [&str; 2] = ["apps_build_lock", "base_lock"];
/// The keys that say whose updates count: files of the base alone.
const KEYS: &str = "usr/share/levitate/release-keys/";
/// What Recipe keeps in a tree beside its files (`levitate_recipe::target::MANIFEST`).
const METADATA: &str = ".recipe-target-metadata.json";
/// The Ginux that Recipe's package carries.
const GINUX: [&str; 3] = ["usr/libexec/ginux/", "usr/libexec/recipe/ginux", "usr/lib64/ginux/"];

/// The three cases in which a change needs a system release (docs/release-engineering.md).
#[derive(Clone, Copy)]
enum Case {
    Distribution,
    Part,
    Release,
}

impl Case {
    fn text(self) -> &'static str {
        match self {
            Self::Distribution => "case 1, it changes what we take from the distribution, the kernel or the start of the computer",
            Self::Part => "case 2, it adds, replaces or removes a part of the system itself",
            Self::Release => "case 3, it cannot work on the installed release",
        }
    }
}

/// The refusal of an update that needs a system release: `what` says why, a line each.
fn needs_release(name: &str, version: &str, case: Case, what: &[String]) -> anyhow::Error {
    anyhow::anyhow!("{name} {version} needs a system release ({}):\n  {}", case.text(), what.join("\n  "))
}

/// One of our programs that is a group. BLOODLOSS has groups of its own, with the Blood ports.
struct Group {
    name: &'static str,
    /// What it is a group for, as people know it.
    program: &'static str,
    folder: &'static str,
    /// Its own folders there, when the folder holds other programs too.
    parts: &'static [&'static str],
    /// The family of its prebuilt, and the package; None for one archive per distro.
    family: &'static str,
    package: Option<&'static str>,
    /// Of the systems with the Blood tools, or of the others.
    blood: bool,
}

const GROUPS: [Group; 9] = [
    Group { name: "firewall", program: "recfirewall", folder: "tools/recfirewall", parts: &[""], family: "tools", package: Some("recfirewall"), blood: false },
    Group { name: "firewall-bloodloss", program: "recfirewall", folder: "blood/firewall", parts: &[""], family: "blood", package: Some("firewall"), blood: true },
    Group { name: "login-screen", program: "reclogin", folder: "tools/reclogin", parts: &[""], family: "login-screen", package: None, blood: false },
    Group { name: "login-screen-bloodloss", program: "reclogin", folder: "blood/login", parts: &[""], family: "login-screen", package: None, blood: true },
    Group { name: "rec-apps", program: "recipe-gui and disk-gui", folder: GUI, parts: &["recipe", "disk"], family: "desktop-apps", package: None, blood: false },
    Group { name: "rec-apps-bloodloss", program: "recipe-gui and disk-gui", folder: GUI, parts: &["recipe", "disk"], family: "desktop-apps", package: None, blood: true },
    Group { name: "recsecret", program: "recsecret", folder: "tools/recsecret", parts: &[""], family: "recsecret", package: None, blood: false },
    Group { name: "web-console", program: "recweb", folder: "tools/recweb", parts: &[""], family: "tools", package: Some("recweb"), blood: false },
    Group { name: "web-console-bloodloss", program: "recweb", folder: "blood/web", parts: &[""], family: "blood", package: Some("web"), blood: true },
];

#[derive(Clone, Copy)]
enum Kind {
    /// Part of every system, with an archive of its own.
    Program,
    /// One of the two apps that a mode of the system decides.
    App,
    Group(&'static Group),
}

/// One of our own programs.
pub struct Own {
    /// Its package.
    pub name: &'static str,
    /// As people know it.
    program: &'static str,
    folder: String,
    /// Its own folders there, when the folder holds other programs too.
    parts: Vec<&'static str>,
    kind: Kind,
}

/// Those of the system `variant`.
fn all(variant: &Variant) -> Result<Vec<Own>> {
    let programs = own_programs::PROGRAMS
        .iter()
        .map(|p| Ok(Own { name: p.name, program: p.name, folder: own_programs::folder(variant, p.name)?, parts: vec![""], kind: Kind::Program }))
        .collect::<Result<Vec<Own>>>()?;
    let apps = own_programs::APPS.iter().map(|app| Own {
        name: app.name,
        program: app.name,
        folder: GUI.to_owned(),
        parts: vec![app.name.trim_end_matches("-gui")],
        kind: Kind::App,
    });
    let groups = GROUPS
        .iter()
        .filter(|g| g.blood == variant.contract.blood_tools)
        .map(|g| Own { name: g.name, program: g.program, folder: g.folder.to_owned(), parts: g.parts.to_vec(), kind: Kind::Group(g) });
    Ok(programs.into_iter().chain(apps).chain(groups).collect())
}

pub fn names(variant: &Variant) -> Result<Vec<&'static str>> {
    Ok(all(variant)?.into_iter().map(|own| own.name).collect())
}

/// One of them by its package's name, or a group by that of its program.
pub fn named(variant: &Variant, name: &str) -> Result<Option<Own>> {
    Ok(all(variant)?.into_iter().find(|own| own.name == name || own.program.split(" and ").any(|program| program == name)))
}

/// The newer version of one program, checked: what the list gets.
pub struct Update {
    pub name: String,
    pub recipe: String,
    pub pins: Option<String>,
    /// The oldest release it is for.
    pub min_serial: u64,
    /// The recipes it is read with: the release's, and its own.
    pub recipes: PathBuf,
    /// Its archive, when it is not uploaded yet.
    pub archive: Option<PathBuf>,
}

/// A package as a release or the list has it.
pub struct Package {
    /// What has it, for people.
    pub of: String,
    pub recipe: String,
    pub pins: Option<String>,
}

impl Package {
    pub fn version(&self) -> Result<String> {
        package_version(&self.recipe, self.pins.as_deref()).with_context(|| format!("the package of {} has no version", self.of))
    }

    /// The one the list names, if it does.
    pub fn listed(list: &List, name: &str) -> Result<Option<Self>> {
        let Some(entry) = list.entry(name) else {
            return Ok(None);
        };
        let pins = format!("{name}.pins");
        let pinned = entry["files"].as_array().into_iter().flatten().any(|file| file["path"] == json!(pins));
        Ok(Some(Self {
            of: format!("the update of {}", entry["date"].as_str().unwrap_or("before")),
            recipe: list.file(&format!("{name}.rhai"))?,
            pins: if pinned { Some(list.file(&pins)?) } else { None },
        }))
    }

    /// The one of the release whose recipes are in `folder`, if it has it.
    pub fn released(folder: &Path, of: &str, name: &str) -> Result<Option<Self>> {
        let read = |kind: &str| -> Result<Option<String>> {
            let file = folder.join(format!("{name}.{kind}"));
            Ok(if file.is_file() { Some(fs::read_to_string(&file)?) } else { None })
        };
        Ok(match read("rhai")? {
            Some(recipe) => Some(Self { of: of.to_owned(), recipe, pins: read("pins")? }),
            None => None,
        })
    }
}

/// The recipes of the release `manifest` is of, unpacked into `folder`.
pub fn release_recipes(manifest: &Value, folder: &Path) -> Result<()> {
    let url = manifest["recipes"]["url"].as_str().context("the release names no recipes archive")?;
    let bytes = remote::fetch_url(url)?.with_context(|| format!("{url} is not there"))?;
    ensure!(json!(super::sha256(&bytes)) == manifest["recipes"]["sha256"], "{url} is not the file the release names");
    fs::create_dir_all(folder)?;
    let archive = folder.with_extension("tar.zst");
    fs::write(&archive, bytes)?;
    unpack_recipes(&archive, folder)
}

pub fn unpack_recipes(archive: &Path, folder: &Path) -> Result<()> {
    fs::create_dir_all(folder)?;
    let status = Command::new("tar").args(["--zstd", "-xf"]).arg(archive).arg("-C").arg(folder).status().context("running tar")?;
    ensure!(status.success(), "{} cannot be unpacked", archive.display());
    Ok(())
}

/// The version of a package: the one of its pins, or in its recipe.
pub fn package_version(recipe: &str, pins: Option<&str>) -> Option<String> {
    match pins {
        Some(pins) => pins.lines().find_map(|line| line.strip_prefix("version ")).map(str::to_owned),
        None => recipe.split_once("const PACKAGE = ")?.1.split_once("version: \"")?.1.split('"').next().map(str::to_owned),
    }
}

/// Find or make the program's archive, write its recipe, and check both against each release from
/// `from` on and the update before. `tried` is the release a new Ginux was tried on.
#[allow(clippy::too_many_arguments)]
pub fn prepare(root: &Path, distro: &Distro, own: &Own, current: &Value, list: &List, from: u64, tried: Option<u64>, notes: &str, work: &Path) -> Result<(Update, Value)> {
    let os = current["os"].as_str().context("the channel names no OS")?;
    let variant = distro_contract::load(root, distro.id())?;
    let backend = variant.contract.profile.packages;
    let version = match own.kind {
        Kind::Group(_) => program_version(root, &own.folder, &own.parts, None)?,
        _ => own_programs::version(&variant, own.name)?,
    };
    let releases = releases(current, from)?;
    let mut then = Vec::new();
    for (serial, manifest) in &releases {
        let release = format!("{os}-{serial}");
        let folder = work.join(&release);
        release_recipes(manifest, &folder)?;
        let Some(has) = Package::released(&folder, &release, own.name)? else {
            let what = format!("{release} has no package {}; it can be updated by itself from the first release that has it on", own.name);
            return Err(needs_release(own.program, &version, Case::Part, &[what]));
        };
        then.push(has);
    }
    let recipes = work.join(format!("{os}-{}", releases.last().context("no release to check")?.0));
    let before = Package::listed(list, own.name)?;
    let newest = then.last().context("no release to check")?;

    // Above what the release has and what the list has.
    let mut have = newest.version()?;
    if let Some(before) = &before {
        let listed = before.version()?;
        if newer(&listed, &have) {
            have = listed;
        }
    }
    let dirty = git(&root.join(&own.folder), &["status", "--porcelain", "--", "."])?;
    ensure!(dirty.is_empty(), "{} has uncommitted changes:\n{dirty}", own.folder);
    let known = match own.kind {
        Kind::Group(_) => program_version(root, &own.folder, &own.parts, Some(current))?,
        _ => have.clone(),
    };
    ensure!(
        newer(&version, &known),
        "{} is {version} here, and systems have {known}; {}",
        own.program,
        if own.folder == GUI { "nothing of it changed".to_owned() } else { format!("give it a higher version in {}/{}", own.folder, if is_blood(&own.folder) { "package.blood" } else { "Cargo.toml" }) }
    );
    let deps = dependencies(root, own, list, from, &work.join(format!("{os}-{from}")))?;

    let mut archive = None;
    let (recipe, pins, sha256) = match own.kind {
        Kind::Program => {
            let (made, recipe) = own_archive(root, distro, own.name, &work.join("archives"))?;
            let (_, sha256) = filled_archive(&recipe).context("the recipe names no archive")?;
            let sha256 = sha256.to_owned();
            archive = Some(made);
            (needing(&recipe, &deps)?, None, sha256)
        }
        Kind::App => {
            let ours = published(root, own.program, &version, "desktop-apps", distro.id(), work)?;
            libraries_of_releases(root, distro, own, &version, &ours, &then, &releases)?;
            let recipe = own_programs::fill(&variant, own.name, &version, &ours.url, &ours.sha256)?;
            (needing(&recipe, &deps)?, None, ours.sha256)
        }
        Kind::Group(group) => {
            let package = group.package.unwrap_or(distro.id());
            let end = format!("/{}-{package}.tar.gz", group.family);
            let ours = code(&fs::read_to_string(root.join("recipes").join(format!("{}.rhai", group.name)))?);
            for has in &then {
                same_packages(group, &version, &has.of, &ours, has, newest)?;
            }
            let made = published(root, own.program, &version, group.family, package, work)?;
            if group.package.is_some() {
                says_version(&made.files.join(own.program), &version)?;
            } else if !is_blood(&own.folder) {
                // A Blood program opens its libraries when it runs; it is not built for a version of them.
                libraries_of_releases(root, distro, own, &version, &made, &then, &releases)?;
            }
            let dated = dated_version(&have, &time::format(time::now())[..10]);
            let recipe = needing(&written(group, &ours, &made, &end, &dated, newest.pins.is_some())?, &deps)?;
            let pins = newest.pins.as_deref().map(|pins| {
                let line = |line: &str| match line.starts_with("version ") {
                    true => format!("version {dated}\n"),
                    false => format!("{line}\n"),
                };
                pins.lines().map(line).collect::<String>()
            });
            (recipe, pins, made.sha256)
        }
    };
    ensure!(
        before.as_ref().is_none_or(|before| !before.recipe.contains(&sha256)),
        "the update before has this same archive ({sha256}); there is nothing to publish"
    );
    let update = Update { name: own.name.to_owned(), recipe, pins, min_serial: from, recipes, archive };
    // First, because Recipe makes nothing here that would start a program.
    let entry = entry(root, &update, notes)?;
    let made = compare(root, &variant.contract.identity.os_id, backend, &update, &version, &then, before.as_ref(), list, tried, work)?;
    if matches!(own.kind, Kind::Program) {
        says_version(&made.join("usr/bin").join(own.name), &version)?;
    }
    Ok((update, entry))
}

/// The archive of one of `own_programs::PROGRAMS` for this distro, in the folder `into`, and its filled
/// recipe. The builder makes both, and it works as root: [`make_archive`] is that part.
fn own_archive(root: &Path, distro: &Distro, name: &str, into: &Path) -> Result<(PathBuf, String)> {
    fs::create_dir_all(into)?;
    let args = ["release", MAKE_ARCHIVE, distro.id(), name].map(std::ffi::OsStr::new);
    let said = crate::util::distro_builder::run_self(root, &[&args[..], &[into.as_os_str()]].concat())?;
    let path = into.join(said.lines().last().context("no archive was named")?);
    let recipe = fs::read_to_string(into.join(format!("{name}.rhai")))?;
    let (_, sha256) = filled_archive(&recipe).context("the recipe names no archive")?;
    ensure!(super::sha256_file(&path)? == sha256, "{} is not the archive its recipe names", path.display());
    Ok((path, recipe))
}

/// The command [`own_archive`] runs as root.
pub const MAKE_ARCHIVE: &str = "make-archive";

pub fn make_archive(args: &[String]) -> Result<()> {
    let [distro, name, into] = args else { bail!("{MAKE_ARCHIVE} DISTRO NAME FOLDER is for app-update") };
    let root = crate::util::repo::repo_root()?;
    let variant = distro_contract::load(&root, distro)?;
    let into = Path::new(into);
    let made = own_programs::archive(&variant, name, into)?;
    fs::write(into.join(format!("{name}.rhai")), own_programs::recipe(&variant, name, &made)?)?;
    println!("{}", made.path.file_name().context("no file name")?.to_string_lossy());
    Ok(())
}

/// Every release the update is for has the libraries its window is built for.
fn libraries_of_releases(
    root: &Path,
    distro: &Distro,
    own: &Own,
    version: &str,
    ours: &Published,
    then: &[Package],
    releases: &[(u64, Value)],
) -> Result<()> {
    let file = ours.url.rsplit('/').next().unwrap_or_default();
    for (has, (_, manifest)) in then.iter().zip(releases) {
        let (url, _) = archive_of(&has.recipe, &format!("/{file}")).with_context(|| format!("{} of {} names no {file}", own.name, has.of))?;
        let place = url.rsplit_once('/').map_or(url, |(place, _)| place);
        let theirs = fetch_manifest(place)?.with_context(|| format!("{place}/prebuilt.json is gone"))?;
        same_libraries(root, distro, own.program, version, &ours.manifest, &theirs, &has.of, manifest)?;
    }
    Ok(())
}

/// Refuses an update whose package differs from the one before it in more than the program's own
/// files; the tree Recipe made of the update. `then` are the releases it is for, `before` the
/// update of it in the list.
#[allow(clippy::too_many_arguments)]
pub fn compare(
    root: &Path,
    id: &str,
    backend: PackageBackend,
    update: &Update,
    version: &str,
    then: &[Package],
    before: Option<&Package>,
    list: &List,
    tried: Option<u64>,
    work: &Path,
) -> Result<PathBuf> {
    let name = &update.name;
    let system = work.join("system");
    pretend(&system, id, backend)?;
    let new = Package { of: "the update".into(), recipe: update.recipe.clone(), pins: update.pins.clone() };
    let (made, files) = tree(root, name, &system, &new, update.archive.as_deref(), &work.join("update"))?;
    let keys: Vec<String> = files.keys().filter(|path| path.starts_with(KEYS)).map(|path| format!("/{path} is beside the release keys")).collect();
    if !keys.is_empty() {
        return Err(needs_release(name, version, Case::Part, &keys));
    }
    let ginux = |files: &BTreeMap<String, String>| -> BTreeMap<String, String> {
        files.iter().filter(|(path, _)| GINUX.iter().any(|part| path.starts_with(part))).map(|(a, b)| (a.clone(), b.clone())).collect()
    };
    // What an earlier update was tried with needs no second trial.
    let mut other_ginux = Vec::new();
    let mut tried_before = false;
    for (has, listed) in then.iter().map(|has| (has, false)).chain(before.map(|before| (before, true))) {
        let (_, old) = tree(root, name, &system, has, None, &work.join(if listed { "before".into() } else { format!("made-{}", has.of) }))?;
        fits(name, version, &has.of, &old, &files)?;
        let same = ginux(&old) == ginux(&files);
        if listed {
            let min = list.entry(name).and_then(|entry| entry["min_serial"].as_u64());
            tried_before = same && min.is_some_and(|min| min <= update.min_serial);
        } else if !same {
            other_ginux.push(has.of.clone());
        }
    }
    if !other_ginux.is_empty() && !tried_before && tried != Some(update.min_serial) {
        bail!(
            "{name} {version} has another Ginux than {}. Run a recipe on an installed system of release {from} with this update and \
             the compiler image that release has, and say so with --ginux-tried-on {from}",
            other_ginux.join(" and "),
            from = update.min_serial
        );
    }
    Ok(made)
}

/// What the program needs a newer version of, as [`NEEDS`] says: the programs whose update the
/// oldest release, with its recipes in `oldest`, must get along with it.
fn dependencies(root: &Path, own: &Own, list: &List, from: u64, oldest: &Path) -> Result<Vec<&'static str>> {
    let mut found = Vec::new();
    for part in &own.parts {
        let file = root.join(&own.folder).join(part).join(NEEDS);
        if !file.exists() {
            continue;
        }
        for line in fs::read_to_string(&file)?.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let mut words = line.split_whitespace();
            let (Some(other), Some(version), None) = (words.next(), words.next(), words.next()) else {
                bail!("{}: not a line `NAME VERSION`: {line}", file.display());
            };
            let other = own_programs::PROGRAMS.iter().map(|p| p.name).find(|name| *name == other && *name != own.name).with_context(|| {
                format!(
                    "{}: {other} is not another program that every system has, and the update would install it: let the program do without it",
                    file.display()
                )
            })?;
            let has = Package::released(oldest, "the oldest release", other)?.with_context(|| format!("release {from} has no package {other}"))?.version()?;
            if !newer(version, &has) {
                continue;
            }
            let there = list.entry(other).is_some_and(|entry| {
                entry["version"].as_str().is_some_and(|has| !newer(version, has)) && entry["min_serial"].as_u64().is_some_and(|min| min <= from)
            });
            ensure!(
                there,
                "{} needs {other} {version}, and release {from} has {has}: publish the update of {other} for the releases from {from} on first",
                own.name
            );
            if !found.contains(&other) {
                found.push(other);
            }
        }
    }
    Ok(found)
}

/// The recipe with `more` in its `deps`.
fn needing(recipe: &str, more: &[&str]) -> Result<String> {
    if more.is_empty() {
        return Ok(recipe.to_owned());
    }
    let list = groups::literal_list(recipe, "let deps = [").unwrap_or_default();
    let all: Vec<String> = list.iter().map(String::as_str).chain(more.iter().copied()).map(|dep| format!("\"{dep}\"")).collect();
    if recipe.contains("let deps = [") {
        return with_deps(recipe, &all.join(", "));
    }
    let (start, end) = recipe.split_once("\nconst SOURCES = ").context("the recipe has no SOURCES")?;
    Ok(format!("{start}\nlet deps = [{}];\n\nconst SOURCES = {end}", all.join(", ")))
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

/// Where `folder` is in git, as the release `manifest` is of has it (this tree's commits without
/// one): the repository, the commit, and the folder in that repository.
fn place(root: &Path, folder: &str, manifest: Option<&Value>) -> Result<(PathBuf, String, String)> {
    // A program's folder is a repository, or a folder of one (`blood/login`), or of this one.
    let module = Path::new(folder).ancestors().find(|at| !at.as_os_str().is_empty() && root.join(at).join(".git").exists());
    let at = match (manifest, module.and_then(Path::to_str)) {
        (None, _) => "HEAD".to_owned(),
        (Some(manifest), Some(module)) => commit(&manifest["source"]["submodules"][module], module)?.to_owned(),
        (Some(manifest), None) => commit(&manifest["source"]["commit"], "its source")?.to_owned(),
    };
    let inside = Path::new(folder).strip_prefix(module.unwrap_or(Path::new("")))?.display().to_string();
    let prefix = if inside.is_empty() { inside } else { format!("{inside}/") };
    Ok((module.map_or(root.to_owned(), |module| root.join(module)), at, prefix))
}

/// Whether the program in `folder` is written in Blood.
fn is_blood(folder: &str) -> bool {
    folder.starts_with("blood/")
}

/// The version of the program in `folder`, as the release `manifest` is of has it (this tree's
/// commits without one): its package.blood's, or its Cargo.toml's, or the workspace's when it
/// takes that one.
///
/// The desktop apps have none of their own: theirs is the time of the last commit that changed
/// one of their `parts`.
fn program_version(root: &Path, folder: &str, parts: &[&str], manifest: Option<&Value>) -> Result<String> {
    let (repo, at, prefix) = place(root, folder, manifest)?;
    if folder == GUI {
        let mut args = vec!["log", "-1", "--format=%ct", &at, "--"];
        args.extend(parts);
        args.extend(["kit", "icons", "CMakeLists.txt"]);
        let time = git(&repo, &args)?;
        let time = time::format(time.parse().with_context(|| format!("no commit of {folder} changed {}", parts.join(", ")))?);
        return Ok(time[..16].replace(['-', 'T', ':'], "."));
    }
    if is_blood(folder) {
        let text = git(&repo, &["show", &format!("{at}:{prefix}package.blood")])?;
        return own_programs::blood_version(&text).with_context(|| format!("{folder}/package.blood has no version"));
    }
    let workspace = match manifest {
        None => "HEAD",
        Some(manifest) => commit(&manifest["source"]["commit"], "its source")?,
    };
    cargo_version(root, &cargo_toml(&repo, &at, &prefix)?, workspace)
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

/// An archive of `LevitateOS/prebuilt`, downloaded, checked and unpacked.
struct Published {
    manifest: distro_builder::prebuilt::Manifest,
    url: String,
    sha256: String,
    /// Where it is unpacked.
    files: PathBuf,
}

/// The archive for exactly this tree's source, unpacked below `work`.
fn published(root: &Path, name: &str, version: &str, family: &str, package: &str, work: &Path) -> Result<Published> {
    let command = distro_builder::cli::Command::PrebuiltKey { family: family.into(), name: package.into(), distro: None };
    let text = crate::util::distro_builder::run_capture(root, &command)?;
    let key = text
        .split_whitespace()
        .rfind(|word| word.len() == 64 && word.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("distro-builder prebuilt key printed no key")?
        .to_owned();
    let place = format!("https://github.com/{}/releases/download/{family}-{}", distro_builder::prebuilt::repository()?, &key[..16]);
    let manifest = fetch_manifest(&place)?.with_context(|| {
        format!(
            "{name} {version} is not in LevitateOS/prebuilt; run cargo xtask prebuilt build {family} {package} and cargo xtask prebuilt publish {family} {package}"
        )
    })?;
    ensure!(
        manifest.key == key && manifest.name == package,
        "{place}/prebuilt.json is of {} {}, not of {package} {key}",
        manifest.name,
        manifest.key
    );
    let archive = manifest.archive.as_ref().context("prebuilt.json names no archive")?;
    ensure!(
        archive.sha256.len() == 64
            && archive.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            && archive.name == format!("{family}-{package}.tar.gz"),
        "prebuilt.json names the archive {:?}",
        archive.name
    );
    let url = format!("{place}/{}", archive.name);
    let file = work.join("archive.tar.gz");
    fs::write(&file, remote::fetch_url(&url)?.with_context(|| format!("{url} is not there"))?)?;
    let found = base::sha256_file(&file)?;
    ensure!(found == archive.sha256, "{url} has the SHA-256 {found}, not {}", archive.sha256);
    let files = work.join("unpacked");
    fs::create_dir(&files)?;
    // The apps' archives name their files ./usr/..., the tools' without the dot.
    let status = Command::new("tar").arg("-xzf").arg(&file).arg("-C").arg(&files).status().context("running tar")?;
    ensure!(status.success(), "{url} cannot be unpacked");
    let sha256 = archive.sha256.clone();
    Ok(Published { manifest, url, sha256, files })
}

/// The published program says it is this version.
fn says_version(program: &Path, version: &str) -> Result<()> {
    let out = Command::new(program).arg("--version").output().context("running the program")?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    ensure!(
        out.status.success() && said.split_whitespace().nth(1) == Some(version),
        "the published {} says {said:?}, not version {version}",
        program.display()
    );
    Ok(())
}

/// The releases an update from `from` on is for, oldest first, each with its channel file.
fn releases(current: &Value, from: u64) -> Result<Vec<(u64, Value)>> {
    let os = current["os"].as_str().context("the channel names no OS")?;
    let serial = current["serial"].as_u64().context("the channel has no serial")?;
    ensure!((1..=serial).contains(&from), "--from-serial {from}: the published release is {serial}");
    (from..=serial)
        .map(|release| Ok((release, if release == serial { current.clone() } else { status::release_asset(os, release)? })))
        .collect()
}

/// An app's build is for the Qt and the system libraries of the release whose own build is `theirs`.
#[allow(clippy::too_many_arguments)]
fn same_libraries(
    root: &Path,
    distro: &Distro,
    name: &str,
    version: &str,
    ours: &distro_builder::prebuilt::Manifest,
    theirs: &distro_builder::prebuilt::Manifest,
    release: &str,
    manifest: &Value,
) -> Result<()> {
    if LIBRARIES.iter().all(|input| ours.inputs.contains_key(*input) && ours.inputs.get(*input) == theirs.inputs.get(*input)) {
        return Ok(());
    }
    // A lock also changes when a package is added to it. What counts is that every package the
    // release had is still the same one.
    let backend = distro_contract::load(root, distro.id())?.contract.profile.packages;
    let (repo, at, _) = place(root, BUILDER, Some(manifest))?;
    let (mut then, mut now) = (BTreeSet::new(), BTreeSet::new());
    for layer in [base::Layer::Base, base::Layer::AppsBuild] {
        let lock = base::lock_path(root, distro, backend, layer);
        let inside = lock.strip_prefix(root.join(BUILDER))?;
        then.extend(locked_packages(&git(&repo, &["show", &format!("{at}:{}", inside.display())])?));
        now.extend(locked_packages(&fs::read_to_string(&lock).with_context(|| format!("reading {}", lock.display()))?));
    }
    ensure!(!then.is_empty(), "the package locks of {release} name no package");
    let differ: Vec<&str> = then.difference(&now).map(|(package, ..)| package.as_str()).collect();
    if differ.is_empty() {
        return Ok(());
    }
    let what = format!("it is built with other libraries (Qt) than {release} has: {}", differ.join(", "));
    Err(needs_release(name, version, Case::Release, &[what]))
}

/// The packages a lock file names: name, version and SHA-256.
fn locked_packages(lock: &str) -> Vec<(String, String, String)> {
    lock.lines()
        .skip_while(|line| !line.starts_with("fn packages()"))
        .filter(|line| line.trim_start().starts_with("[\""))
        .filter_map(|line| {
            // ["name", "version", "URL", "SHA-256"]
            let fields: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
            let [package, id, _, sha256] = fields[..] else { return None };
            Some((package.to_owned(), id.to_owned(), sha256.to_owned()))
        })
        .collect()
}

/// Recipe's own command on this computer.
fn recipe_command(root: &Path) -> Result<Command> {
    let mut command = Command::new(crate::util::repo::cargo_bin(root, "levitate-recipe", "recipe")?);
    command.env_remove("GINUX_BIN").env_remove("GINUX_ROOT").env_remove("RECIPE_WORKER_BIN");
    Ok(command)
}

/// The recipe without the lines that are only a comment.
fn code(recipe: &str) -> String {
    recipe.lines().filter(|line| !line.trim_start().starts_with("//")).map(|line| format!("{line}\n")).collect()
}

/// The addresses the recipe names, each with the SHA-256 after it.
fn sources_of(recipe: &str) -> impl Iterator<Item = (&str, &str)> {
    recipe.split("url: \"").skip(1).filter_map(|source| {
        let (url, after) = source.split_once('"')?;
        Some((url, after.split_once("sha256: \"")?.1.split('"').next()?))
    })
}

/// The archive whose address ends with `end`: its address and SHA-256.
pub fn archive_of<'a>(recipe: &'a str, end: &str) -> Option<(&'a str, &'a str)> {
    sources_of(recipe).find(|(url, _)| url.ends_with(end))
}

/// The archive of one of `own_programs::PROGRAMS`: the one source that is filled in, for this kind of system.
pub fn filled_archive(recipe: &str) -> Option<(&str, &str)> {
    sources_of(recipe).find(|(url, _)| url.contains("/releases/download/own-"))
}

/// The text of `const NAME = #{ ... };`, as it stands.
fn table<'a>(code: &'a str, name: &str) -> &'a str {
    let start = format!("const {name} = ");
    code.split_once(&start).and_then(|(_, rest)| rest.split_once("\n};")).map_or("", |(text, _)| text)
}

/// The groups and distribution packages under the program are those of the release.
fn same_packages(group: &Group, version: &str, release: &str, ours: &str, has: &Package, newest: &Package) -> Result<()> {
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
        return Err(needs_release(group.program, version, Case::Distribution, &what));
    }
    if table(ours, "ACCOUNTS") != table(&theirs, "ACCOUNTS") {
        let what = format!("it has other accounts than in {release}");
        return Err(needs_release(group.program, version, Case::Part, &[what]));
    }
    Ok(())
}

/// This tree's recipe with the archive, the version and the tools it needs.
fn written(group: &Group, ours: &str, archive: &Published, end: &str, dated: &str, pinned: bool) -> Result<String> {
    let (url, sha256) = archive_of(ours, end).with_context(|| format!("recipes/{}.rhai names no archive {end}", group.name))?;
    let mut recipe = ours.replacen(url, &archive.url, 1).replacen(sha256, &archive.sha256, 1);
    if !pinned {
        let version = package_version(ours, None).with_context(|| format!("recipes/{}.rhai has no version", group.name))?;
        recipe = recipe.replacen(&format!("version: \"{version}\""), &format!("version: \"{dated}\""), 1);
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

/// What Recipe makes of `package` on the OS at `system`: the folder, and every path but folders,
/// with its mode and its SHA-256 or where it links to. `archive` is not at its address yet.
fn tree(root: &Path, name: &str, system: &Path, package: &Package, archive: Option<&Path>, work: &Path) -> Result<(PathBuf, BTreeMap<String, String>)> {
    let folder = work.join("recipes");
    fs::create_dir_all(&folder)?;
    let file = folder.join(format!("{name}.rhai"));
    // The programs below it add nothing to its own tree.
    let alone = if package.recipe.contains("let deps = [") { with_deps(&package.recipe, "")? } else { package.recipe.clone() };
    fs::write(&file, alone)?;
    if let Some(pins) = &package.pins {
        fs::write(folder.join(format!("{name}.pins")), pins)?;
    }
    let result = work.join("result.json");
    let mut command = recipe_command(root)?;
    command
        .arg("install")
        .arg(&file)
        .args(["--no-activate", "--json", "--state-dir"])
        .arg(work.join("state"))
        .arg("--build-dir")
        .arg(work.join("build"))
        .arg("--json-output")
        .arg(&result)
        .env("RECIPE_HOST_LIBC_ROOT", system);
    let here: Vec<PathBuf> = archive.map(Path::to_owned).into_iter().chain(remote::trial_assets(&package.recipe)).collect();
    if !here.is_empty() {
        // Recipe takes a download from its store first.
        let store = work.join("cache/sha256");
        fs::create_dir_all(&store)?;
        for file in here {
            fs::copy(&file, store.join(super::sha256_file(&file)?))?;
        }
        command.env("RECIPE_CACHE_DIR", work.join("cache"));
    }
    let out = command.output().context("running recipe install")?;
    ensure!(out.status.success(), "Recipe cannot make {name} of {}: {}", package.of, String::from_utf8_lossy(&out.stderr).trim());
    let made: Value = serde_json::from_slice(&fs::read(&result)?)?;
    let made = PathBuf::from(made["outputs"]["system"].as_str().context("the recipe made no system tree")?);
    let mut found = BTreeMap::new();
    list(&made, &made, &mut found)?;
    // The owners and modes Recipe gives them on a system stand in a file of their own.
    if found.remove(METADATA).is_some() {
        let metadata: Value = serde_json::from_slice(&fs::read(made.join(METADATA))?)?;
        for (path, what) in &mut found {
            let entry = &metadata["entries"][path.as_str()];
            what.push_str(&["mode", "uid", "gid", "user", "group", "xattrs"].map(|field| format!(" {}", entry[field])).concat());
        }
    }
    ensure!(!found.is_empty(), "the recipe made an empty system tree");
    Ok((made, found))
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

/// The files of a service, a timer or what else the init system or D-Bus starts.
fn is_service(path: &str) -> bool {
    path.contains("/systemd/") || path.contains("/dbus-1/services/") || path.contains("/dbus-1/system-services/")
}

fn fits(name: &str, version: &str, of: &str, old: &BTreeMap<String, String>, new: &BTreeMap<String, String>) -> Result<()> {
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
            what.push(format!("/{path} {change} {of}: it decides what starts with the computer"));
        } else if path.starts_with("etc/") {
            what.push(format!("/{path} {change} {of}: what is under /etc is for people to edit"));
        } else if path.starts_with("usr/lib/sysusers.d/") {
            what.push(format!("/{path} {change} {of}: it makes the accounts of the system"));
        } else if is_service(path) && (then.is_none() || now.is_none()) {
            what.push(format!("/{path} {change} {of}: it is a service"));
        } else {
            brought.push(format!("/{path} {change} {of}"));
        }
    }
    if !what.is_empty() {
        return Err(needs_release(name, version, Case::Part, &what));
    }
    if !brought.is_empty() {
        eprintln!("[info] {}", brought.join("\n[info] "));
    }
    Ok(())
}

/// The entry of `update` in the list: what an index has of a recipe, with the date and `notes`.
pub fn entry(root: &Path, update: &Update, notes: &str) -> Result<Value> {
    let name = &update.name;
    let file = update.recipes.join(format!("{name}.rhai"));
    fs::write(&file, &update.recipe)?;
    let mut files = vec![(format!("{name}.rhai"), &update.recipe)];
    if let Some(pins) = &update.pins {
        fs::write(file.with_extension("pins"), pins)?;
        files.push((format!("{name}.pins"), pins));
    }
    let out = recipe_command(root)?
        .arg("info")
        .arg(&file)
        .arg("--recipes-path")
        .arg(&update.recipes)
        .arg("--json")
        .output()
        .context("running recipe info")?;
    ensure!(out.status.success(), "Recipe does not read the recipe: {}", String::from_utf8_lossy(&out.stderr).trim());
    let info: Value = serde_json::from_slice(&out.stdout).context("recipe info printed no JSON")?;
    ensure!(
        info["runs_in"] == "host",
        "the recipe of {name} starts a program (it runs in {}); an update of the system only unpacks what we made",
        info["runs_in"].as_str().unwrap_or("an unknown place")
    );
    let mut entry = json!({});
    for field in ["name", "version", "description", "about", "needs", "deps", "build_deps", "steps", "functions", "upstream", "runs_in"] {
        entry[field] = info.get(field).with_context(|| format!("recipe info says no {field}"))?.clone();
    }
    ensure!(entry["name"] == json!(name), "the recipe {name}.rhai is of {}", entry["name"]);
    entry["files"] = files
        .iter()
        .map(|(path, text)| json!({ "path": path, "sha256": super::sha256(text.as_bytes()), "bytes": text.len() }))
        .collect();
    entry["date"] = json!(time::format(time::now())[..10]);
    entry["notes"] = json!(notes);
    entry["min_serial"] = json!(update.min_serial);
    Ok(entry)
}
