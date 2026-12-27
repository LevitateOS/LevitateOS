//! `release app-update DISTRO TOOL`: one of the system's own rec* tools by itself, signed inside
//! the channel file like Firefox (`app_update`). Design: docs/release-engineering.md, section 8,
//! item 8.
//!
//! The program is the archive published in `LevitateOS/prebuilt` for exactly this tree's source.
//! Systems never look there for something newer: the signed recipe names the one archive, with its
//! SHA-256. An update brings the tool's programs (and an app's polkit policy), and those of its
//! other files under /usr that changed since a release it is for: a service file, a menu entry, an
//! icon. A file under /etc, a new service, Recipe's runtime, the Qt an app is built for or
//! recinit-boot, recboot's program that starts the computer, come with a system release: the
//! update is refused, and the refusal names the case ([`Case`]).
//! `--leave-out` publishes without such a change, when the program works on the release without it.
//!
//! A tool that needs a newer version of another one says so in the file `UPDATE-NEEDS` of its
//! folder, a line `NAME VERSION` each. What a release does not have itself becomes a dependency of
//! the signed recipe on the other's update, so Recipe installs both in one change or neither.
//! It can name the tools of the base only. The programs that are a group (`group_update`) are not
//! on every computer, and a dependency would install them.

use anyhow::{Context, Result, bail, ensure};
use distro_contract::profile::PackageBackend;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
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
    /// Its other files on a system.
    own: &'static [Own],
    /// Folders and files of the submodule that may hold more than `own` names: a change there that
    /// `own` does not name needs a system release.
    watched: &'static [&'static str],
}

/// A file of a tool beside its programs. Recipe has the same paths for those under /usr.
struct Own {
    /// In the submodule.
    source: &'static str,
    /// On the systems with this package format (systemd with RPM, OpenRC with apk); None for both.
    on: Option<PackageBackend>,
    path: &'static str,
}

const fn own(source: &'static str, path: &'static str) -> Own {
    Own { source, on: None, path }
}

const fn systemd(source: &'static str, path: &'static str) -> Own {
    Own { source, on: Some(PackageBackend::Rpm), path }
}

const fn openrc(source: &'static str, path: &'static str) -> Own {
    Own { source, on: Some(PackageBackend::Apk), path }
}

/// The three cases in which a change needs a system release (docs/release-engineering.md).
#[derive(Clone, Copy)]
pub enum Case {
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
pub fn needs_release(name: &str, version: &str, case: Case, what: &[String]) -> anyhow::Error {
    anyhow::anyhow!("{name} {version} needs a system release ({}):\n  {}", case.text(), what.join("\n  "))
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
            own: &[
                own(
                    concat!($part, "/data/org.levitateos.", $part, ".desktop"),
                    concat!("usr/share/applications/org.levitateos.", $part, ".desktop"),
                ),
                own(
                    concat!("icons/org.levitateos.", $part, ".svg"),
                    concat!("usr/share/icons/hicolor/scalable/apps/org.levitateos.", $part, ".svg"),
                ),
            ],
            watched: &[],
        }
    };
}

pub const TOOLS: [Tool; 8] = [
    // recab writes its service into the other root itself, at `recab copy` and `recab update`: no
    // app update brings a changed one.
    Tool { name: "recab", package: Some("recab"), folder: "tools/recab", part: "", programs: &[("recab", "usr/bin/recab")], own: &[], watched: &["src/services", "src/package.rs"] },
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
        own: &[
            systemd("dist/recagent.socket", "usr/lib/systemd/system/recagent.socket"),
            systemd("dist/recagent@.service", "usr/lib/systemd/system/recagent@.service"),
            systemd("dist/recagent-stop.socket", "usr/lib/systemd/system/recagent-stop.socket"),
            systemd("dist/recagent-stop@.service", "usr/lib/systemd/system/recagent-stop@.service"),
            systemd("dist/recagent-rules.socket", "usr/lib/systemd/system/recagent-rules.socket"),
            systemd("dist/recagent-watch.path", "usr/lib/systemd/system/recagent-watch.path"),
            systemd("dist/recagent-watch.service", "usr/lib/systemd/system/recagent-watch.service"),
            systemd("dist/recagent.conf", "usr/lib/tmpfiles.d/recagent.conf"),
            own("dist/org.levitateos.recagent.policy", "usr/share/polkit-1/actions/org.levitateos.recagent.policy"),
            openrc("dist/recagent.openrc", "etc/init.d/recagent"),
            own("dist/recagent-notice.sh", "etc/profile.d/recagent-notice.sh"),
            own("dist/recagent-notice.desktop", "etc/xdg/autostart/recagent-notice.desktop"),
        ],
        watched: &["dist"],
    },
    Tool {
        name: "recboot",
        package: Some("recboot"),
        folder: "tools/recboot", part: "",
        programs: &[("recboot", "usr/bin/recboot")],
        own: &[
            systemd("dist/recboot-refresh.service", "usr/lib/systemd/system/recboot-refresh.service"),
            openrc("dist/recboot-refresh.openrc", "etc/init.d/recboot-refresh"),
        ],
        // recinit-boot starts the computer: no update brings it.
        watched: &["dist", RECINIT_BOOT],
    },
    Tool {
        name: "recipe",
        package: Some("levitate-recipe"),
        folder: "tools/recipe", part: "",
        programs: &[("recipe", "usr/bin/recipe"), ("recipe-ginux-guard", "usr/libexec/recipe/recipe-ginux-guard")],
        own: &[
            own("data/environment.conf", "usr/lib/environment.d/50-recipe.conf"),
            own("data/profile.sh", "etc/profile.d/recipe.sh"),
            own("data/sudoers-recipe-ginux", "etc/sudoers.d/recipe-ginux"),
        ],
        // What it sets up of the runtime it runs programs with, which is the release's.
        watched: &["src/bin/recipe/runtime.rs", "bootstrap/ginux-build-image.json", "bootstrap/minimal-runtime.json"],
    },
    Tool {
        name: "recmcp",
        package: Some("recmcp"),
        folder: "tools/recmcp", part: "",
        programs: &[("recmcp", "usr/bin/recmcp")],
        own: &[
            systemd("system/usr/lib/systemd/user/recmcp-connect.path", "usr/lib/systemd/user/recmcp-connect.path"),
            systemd("system/usr/lib/systemd/user/recmcp-connect.service", "usr/lib/systemd/user/recmcp-connect.service"),
            openrc("system/etc/profile.d/recmcp-connect.sh", "etc/profile.d/recmcp-connect.sh"),
            own("system/etc/codex/config.toml.in", "etc/codex/config.toml"),
        ],
        watched: &["system/etc", "system/usr"],
    },
    Tool {
        name: "recupdate",
        package: Some("recupdate"),
        folder: "tools/recupdate", part: "",
        programs: &[("recupdate", "usr/bin/recupdate")],
        own: &[
            systemd("dist/recupdate-notice.service", "usr/lib/systemd/system/recupdate-notice.service"),
            systemd("dist/recupdate-notice.timer", "usr/lib/systemd/system/recupdate-notice.timer"),
            systemd("dist/recupdate-after-update.service", "usr/lib/systemd/system/recupdate-after-update.service"),
            openrc("dist/recupdate-notice.periodic", "etc/periodic/hourly/recupdate-notice"),
            openrc("dist/recupdate-after-update.openrc", "etc/init.d/recupdate-after-update"),
            own("dist/recupdate-notify.desktop", "etc/xdg/autostart/recupdate-notify.desktop"),
        ],
        watched: &["dist"],
    },
];

pub const GUI: &str = "tools/gui";
const GINUX: &str = "tools/ginux";
const BUILDER: &str = "distro/builder";
/// recupdate and Recipe, from the versions on that read the channel's list `more`.
const READ_MORE: [(&str, &str); 2] = [("recipe", "0.5.0"), ("recupdate", "0.4.0")];
/// The source of recboot's program in the initramfs.
const RECINIT_BOOT: &str = "src/bin/recinit_boot.rs";
/// Where a tool says which others it needs.
const NEEDS: &str = "UPDATE-NEEDS";
/// The inputs of an app's prebuilt that say which Qt and system libraries it is built for.
pub const LIBRARIES: [&str; 2] = ["apps_build_lock", "base_lock"];

impl Tool {
    /// Its programs on a system with `backend`.
    fn programs(&self, backend: PackageBackend) -> Vec<(&'static str, &'static str)> {
        let mut programs = self.programs.to_vec();
        // rec-power is in AcornOS's base alone.
        if self.name == "recboot" && backend == PackageBackend::Apk {
            programs.push(("rec-power", "usr/bin/rec-power"));
        }
        programs
    }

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

/// What the channel gets for a tool or a group.
pub struct Update {
    /// The program's version.
    pub version: String,
    /// The package's, where it is another one and no pins file has it.
    pub package: Option<String>,
    pub recipe: String,
    pub pins: Option<String>,
    pub url: String,
    pub sha256: String,
    /// Whether the recupdate and Recipe of 1.3 cannot take it, so that it goes where they do not
    /// look (`more` in the channel's `app_updates`).
    pub more: bool,
}

pub fn git(repo: &Path, args: &[&str]) -> Result<String> {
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
pub fn place(root: &Path, folder: &str, manifest: Option<&Value>) -> Result<(PathBuf, String, String)> {
    let module = root.join(folder).join(".git").exists();
    let at = match manifest {
        None => "HEAD".to_owned(),
        Some(manifest) if module => commit(&manifest["source"]["submodules"][folder], folder)?.to_owned(),
        Some(manifest) => commit(&manifest["source"]["commit"], "its source")?.to_owned(),
    };
    Ok(if module { (root.join(folder), at, String::new()) } else { (root.to_owned(), at, format!("{folder}/")) })
}

/// The version of the program in `folder`, as the release `manifest` is of has it (this tree's
/// commits without one): its Cargo.toml's, or the workspace's when it takes that one.
///
/// The desktop apps have none of their own: theirs is the time of the last commit that changed
/// one of their `parts`.
pub fn program_version(root: &Path, folder: &str, parts: &[&str], manifest: Option<&Value>) -> Result<String> {
    let (repo, at, prefix) = place(root, folder, manifest)?;
    if folder == GUI {
        let mut args = vec!["log", "-1", "--format=%ct", &at, "--"];
        args.extend(parts);
        args.extend(["kit", "icons", "CMakeLists.txt"]);
        let time = git(&repo, &args)?;
        let time = time::format(time.parse().with_context(|| format!("no commit of {folder} changed {}", parts.join(", ")))?);
        return Ok(time[..16].replace(['-', 'T', ':'], "."));
    }
    let workspace = match manifest {
        None => "HEAD",
        Some(manifest) => commit(&manifest["source"]["commit"], "its source")?,
    };
    cargo_version(root, &cargo_toml(&repo, &at, &prefix)?, workspace)
}

/// The version of `tool` this tree's commits have.
pub fn version_here(root: &Path, tool: &Tool) -> Result<String> {
    program_version(root, tool.folder, &[tool.part], None)
}

pub fn commit<'a>(value: &'a Value, what: &str) -> Result<&'a str> {
    value
        .as_str()
        .filter(|c| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .with_context(|| format!("the release names no commit of {what}"))
}

pub fn fetch_manifest(place: &str) -> Result<Option<distro_builder::prebuilt::Manifest>> {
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

/// What the program in the folders `at` needs a newer version of, as [`NEEDS`] says.
fn needs(root: &Path, name: &str, at: &[PathBuf]) -> Result<Vec<(&'static Tool, String)>> {
    let mut found = Vec::new();
    for folder in at {
        let file = root.join(folder).join(NEEDS);
        if !file.exists() {
            continue;
        }
        for line in fs::read_to_string(&file)?.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let mut words = line.split_whitespace();
            let (Some(other), Some(version), None) = (words.next(), words.next(), words.next()) else {
                bail!("{}: not a line `NAME VERSION`: {line}", file.display());
            };
            let needed = named(other).filter(|tool| tool.name != name).with_context(|| {
                format!(
                    "{}: {other} is not another tool of the base; a program that is not on every computer cannot be needed, \
                     because the update would install it: let the program do without it",
                    file.display()
                )
            })?;
            found.push((needed, version.to_owned()));
        }
    }
    Ok(found)
}

/// The tools whose update that of `name` (in the folders `at`) must bring along on the releases
/// from `oldest` on. `more` says where the update goes: one that 1.3 takes needs others it takes.
pub fn dependencies(root: &Path, name: &str, at: &[PathBuf], current: &Value, oldest: &(u64, Value), more: bool) -> Result<Vec<&'static str>> {
    let (from, oldest) = oldest;
    let mut found = Vec::new();
    for (other, version) in needs(root, name, at)? {
        let released = program_version(root, other.folder, &[other.part], Some(oldest))?;
        if !newer(&version, &released) {
            continue;
        }
        let there = ["more", "apps"]
            .iter()
            .filter(|list| more || **list == "apps")
            .flat_map(|list| current["app_updates"][*list].as_array().into_iter().flatten())
            .any(|app| {
                app["name"].as_str() == Some(other.name)
                    && app["app_version"].as_str().is_some_and(|has| !newer(&version, has))
                    && app["min_serial"].as_u64().is_some_and(|min| min <= *from)
            });
        ensure!(
            there,
            "{name} needs {} {version}, and release {from} has {released}: publish the update of {} for the releases from {from} on first",
            other.name,
            other.name
        );
        if !found.contains(&other.name) {
            found.push(other.name);
        }
    }
    Ok(found)
}

/// What an update of `tool` must bring besides its programs, as places in [`Tool::own`]: what
/// changed since the release `manifest` is of. Refuses what only a release can bring.
fn changed_own(
    root: &Path,
    tool: &Tool,
    version: &str,
    backend: PackageBackend,
    since: &str,
    manifest: &Value,
    left_out: &[&str],
) -> Result<Vec<usize>> {
    let (repo, then, _) = place(root, tool.folder, Some(manifest))?;
    let mut args = vec!["diff", "--no-renames", "--name-status", &then, "HEAD", "--"];
    args.extend(tool.own.iter().map(|own| own.source).chain(tool.watched.iter().copied()));
    if args.last() == Some(&"--") {
        return Ok(Vec::new());
    }
    let (mut brought, mut start, mut part, mut release) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for line in git(&repo, &args)?.lines() {
        let (kind, source) = line.split_once('\t').context("git diff printed no name")?;
        if left_out.contains(&source) {
            continue;
        }
        let named = tool.own.iter().position(|own| own.source == source);
        let Some((at, own)) = named.map(|at| (at, &tool.own[at])) else {
            if source == RECINIT_BOOT {
                start.push(format!("{source} changed since {since}: recinit-boot starts the computer"));
            } else if tool.name == "recipe" {
                release.push(format!("{source} changed since {since}: Recipe runs programs with the runtime the release has"));
            } else {
                part.push(format!("{source} changed since {since}, and it is none of the files an update knows"));
            }
            continue;
        };
        if own.on.is_some_and(|on| on != backend) {
            continue;
        }
        let service = own.path.contains("/systemd/");
        if own.path.starts_with("etc/") {
            part.push(format!("/{} changed since {since} ({source}): what is under /etc is for people to edit", own.path));
        } else if kind == "D" {
            part.push(format!("/{} is gone since {since} ({source})", own.path));
        } else if kind == "A" && service {
            part.push(format!("/{} is a new service since {since} ({source})", own.path));
        } else {
            brought.push(at);
        }
    }
    let advice = |mut what: Vec<String>| {
        what.push("if the program works on the release without one of these, publish it without: --leave-out SOURCE[,SOURCE]".into());
        what
    };
    if !start.is_empty() {
        return Err(needs_release(tool.name, version, Case::Distribution, &advice(start)));
    }
    if !part.is_empty() {
        return Err(needs_release(tool.name, version, Case::Part, &advice(part)));
    }
    if !release.is_empty() {
        return Err(needs_release(tool.name, version, Case::Release, &advice(release)));
    }
    Ok(brought)
}

/// Whether the release `manifest` is of has another Ginux than this tree, which Recipe runs.
fn other_ginux(root: &Path, tool: &Tool, manifest: &Value) -> Result<bool> {
    Ok(tool.name == "recipe"
        && commit(&manifest["source"]["submodules"][GINUX], GINUX)? != git(&root.join(GINUX), &["rev-parse", "HEAD"])?)
}

/// An archive of `LevitateOS/prebuilt`, downloaded, checked and unpacked.
pub struct Published {
    pub manifest: distro_builder::prebuilt::Manifest,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
    /// Where it is unpacked.
    pub files: PathBuf,
}

/// The archive for exactly this tree's source, unpacked below `work`.
pub fn published(root: &Path, name: &str, version: &str, family: &str, package: &str, work: &Path) -> Result<Published> {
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
    base::curl(&url, &file)?;
    let found = base::sha256_file(&file)?;
    ensure!(found == archive.sha256, "{url} has the SHA-256 {found}, not {}", archive.sha256);
    let files = work.join("unpacked");
    fs::create_dir(&files)?;
    // The apps' archives name their files ./usr/..., the tools' without the dot.
    let status = Command::new("tar").arg("-xzf").arg(&file).arg("-C").arg(&files).status().context("running tar")?;
    ensure!(status.success(), "{url} cannot be unpacked");
    let (sha256, bytes) = (archive.sha256.clone(), archive.bytes);
    Ok(Published { manifest, url, sha256, bytes, files })
}

/// The published program says it is this version.
pub fn says_version(program: &Path, version: &str) -> Result<()> {
    let out = Command::new(program).arg("--version").output().context("running the program")?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    ensure!(
        out.status.success() && said.split_whitespace().nth(1) == Some(version),
        "the published {} says {said:?}, not version {version}",
        program.display()
    );
    Ok(())
}

/// `folder` is committed, and the version here is above what systems have.
pub fn newer_here(root: &Path, name: &str, folder: &str, version: &str, have: &str) -> Result<()> {
    let dirty = git(&root.join(folder), &["status", "--porcelain", "--", "."])?;
    ensure!(dirty.is_empty(), "{folder} has uncommitted changes:\n{dirty}");
    ensure!(
        newer(version, have),
        "{name} is {version} here, and systems have {have}; give it a higher version in {folder}/Cargo.toml"
    );
    Ok(())
}

/// The releases an update from `from` on is for, oldest first, each with its channel file.
pub fn releases(current: &Value, from: u64) -> Result<Vec<(u64, Value)>> {
    let os = current["os"].as_str().context("the channel names no OS")?;
    let serial = current["serial"].as_u64().context("the channel has no serial")?;
    ensure!((1..=serial).contains(&from), "--from-serial {from}: the published release is {serial}");
    (from..=serial)
        .map(|release| Ok((release, if release == serial { current.clone() } else { status::release_asset(os, release)? })))
        .collect()
}

/// Write the signed recipes of `deps` from the channel into `folder`, as a system keeps them.
pub fn write_deps(current: &Value, deps: &[&str], folder: &Path) -> Result<()> {
    for app in super::app_update::updates_of(current) {
        for file in app["files"].as_array().into_iter().flatten() {
            if let (Some(path), Some(text)) = (file["path"].as_str(), file["text"].as_str())
                && deps.iter().any(|dep| path == format!("{dep}.rhai"))
            {
                fs::write(folder.join(path), text)?;
            }
        }
    }
    Ok(())
}

/// How the one who publishes says what the checks here cannot know.
#[derive(Default)]
pub struct Said<'a> {
    pub ginux_checked: bool,
    /// Sources of the tool whose change the update goes out without.
    pub left_out: Vec<&'a str>,
}

/// Find and check the tool's archive and write its recipe. `now` is the version systems have from
/// an earlier update; `from` the oldest release it is for.
pub fn prepare(root: &Path, distro: &Distro, tool: &Tool, current: &Value, now: Option<&str>, from: u64, said: &Said<'_>) -> Result<Update> {
    let version = version_here(root, tool)?;
    let released = program_version(root, tool.folder, &[tool.part], Some(current))?;
    newer_here(root, tool.name, tool.folder, &version, now.unwrap_or(&released))?;

    let os = current["os"].as_str().context("the channel names no OS")?;
    let releases = releases(current, from)?;
    let backend = distro_contract::load(root, distro.id())?.contract.profile.packages;
    for source in &said.left_out {
        let known = tool.own.iter().any(|own| own.source == *source) || tool.watched.iter().any(|path| source.starts_with(path));
        ensure!(known, "--leave-out {source}: {} has no such file that decides anything", tool.name);
        eprintln!("[warn] this update goes out without the change of {}/{source}; it comes with the next system release", tool.folder);
    }
    // What an earlier update brought, this one brings too.
    let before = super::app_update::text_of(current, tool.name, "rhai").unwrap_or("");
    let mut brought: Vec<usize> =
        (0..tool.own.len()).filter(|at| before.contains(&format!("\"{}\"", tool.own[*at].path))).collect();
    for (release, manifest) in &releases {
        let since = format!("{os}-{release}");
        if other_ginux(root, tool, manifest)? {
            let text = format!("{since} has another Ginux than this tree, and Recipe runs the one the release has");
            if !said.ginux_checked {
                let what = [text, "try it with that Ginux and pass --works-with-release-ginux, or publish it with a system release".into()];
                return Err(needs_release(tool.name, &version, Case::Release, &what));
            }
            eprintln!("[warn] {text}");
        }
        brought.extend(changed_own(root, tool, &version, backend, &since, manifest, &said.left_out)?);
    }
    brought.sort_unstable();
    brought.dedup();
    let more = !brought.is_empty();
    // A computer reads `more` only with both, so until then neither of the two may be there.
    if more && READ_MORE.iter().any(|(name, _)| *name == tool.name) && !reads_more(root, current, &releases[0])? {
        let leave: BTreeSet<&str> = said.left_out.iter().copied().chain(brought.iter().map(|at| tool.own[*at].source)).collect();
        bail!(
            "{} must go into the list the installed release reads. Leave these out: --leave-out {}",
            tool.name,
            leave.into_iter().collect::<Vec<_>>().join(",")
        );
    }
    let deps = dependencies(root, tool.name, &[Path::new(tool.folder).join(tool.part)], current, &releases[0], more)?;

    let (family, package) = tool.prebuilt(distro.id());
    let work = tempfile::tempdir()?;
    let archive = published(root, tool.name, &version, family, &package, work.path())?;
    if tool.package.is_none() {
        for (release, then) in &releases {
            let theirs = released_apps(root, then, distro.id())?;
            same_libraries(root, distro, tool.name, &version, &archive.manifest, &theirs, &format!("{os}-{release}"), then)?;
        }
    }
    let mut files: Vec<&str> = tool.programs(backend).into_iter().map(|(file, _)| file).chain(tool.notices().iter().copied()).collect();
    if tool.package.is_none() {
        files.extend(brought.iter().map(|at| tool.own[*at].path));
    }
    let missing: Vec<&str> = files.iter().copied().filter(|name| !archive.files.join(name).is_file()).collect();
    ensure!(missing.is_empty(), "{} does not hold {}", archive.url, missing.join(", "));
    if tool.package.is_some() {
        says_version(&archive.files.join(tool.name), &version)?;
    }

    let mut own = Vec::new();
    for at in brought {
        let Own { source, path, .. } = tool.own[at];
        eprintln!("[info] it brings /{path} too");
        // An app's archive has them; a tool's has only the programs.
        let text = match tool.package {
            Some(_) => Some(fs::read_to_string(root.join(tool.folder).join(source)).with_context(|| format!("reading {source}"))?),
            None => None,
        };
        own.push((path, text));
    }
    let recipe = recipe(tool, &version, os, backend, &archive, &own, &deps);
    let written = work.path().join(format!("{}.rhai", tool.name));
    fs::write(&written, &recipe)?;
    write_deps(current, &deps, work.path())?;
    read_by_recipe(root, &written)?;
    Ok(Update { version, package: None, recipe, pins: None, url: archive.url, sha256: archive.sha256, more })
}

/// Whether the computers of the release `from` read `more`: that release, or an update in `apps`
/// for it, has each of [`READ_MORE`].
fn reads_more(root: &Path, current: &Value, from: &(u64, Value)) -> Result<bool> {
    let (serial, manifest) = from;
    for (name, first) in READ_MORE {
        let tool = named(name).with_context(|| format!("{name} is not a tool"))?;
        let released = program_version(root, tool.folder, &[tool.part], Some(manifest))?;
        let updated = current["app_updates"]["apps"].as_array().into_iter().flatten().any(|app| {
            app["name"].as_str() == Some(name)
                && app["app_version"].as_str().is_some_and(|has| !newer(first, has))
                && app["min_serial"].as_u64().is_some_and(|min| min <= *serial)
        });
        if newer(first, &released) && !updated {
            return Ok(false);
        }
    }
    Ok(true)
}

/// An app's build is for the Qt and the system libraries of the release whose own build is `theirs`.
#[allow(clippy::too_many_arguments)]
pub fn same_libraries(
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
pub fn recipe_command(root: &Path) -> Result<Command> {
    let mut command = Command::new(crate::util::repo::cargo_bin(root, "levitate-recipe", "recipe")?);
    command.env_remove("GINUX_BIN").env_remove("GINUX_ROOT").env_remove("RECIPE_WORKER_BIN");
    Ok(command)
}

fn read_by_recipe(root: &Path, recipe: &Path) -> Result<()> {
    let out = recipe_command(root)?.arg("info").arg(recipe).output().context("running recipe info")?;
    ensure!(out.status.success(), "Recipe does not read the recipe: {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(())
}

/// The recipe that puts the programs of the archive in their places, and the `own` files: those
/// with a text here, the others from the archive.
fn recipe(
    tool: &Tool,
    version: &str,
    os: &str,
    backend: PackageBackend,
    archive: &Published,
    own: &[(&str, Option<String>)],
    deps: &[&str],
) -> String {
    let Published { url, sha256, bytes, .. } = archive;
    let libc = match backend {
        PackageBackend::Rpm => "glibc",
        PackageBackend::Apk => "musl",
    };
    let name = tool.name;
    let mut placed: String = tool
        .programs(backend)
        .into_iter()
        .map(|(file, path)| {
            let mode = if path.ends_with(".policy") { "0o644" } else { "0o755" };
            format!("    [\"{file}\", \"{path}\", {mode}],\n")
        })
        .collect();
    for notice in tool.notices() {
        let file = notice.rsplit('/').next().unwrap_or(notice);
        placed.push_str(&format!("    [\"{notice}\", \"usr/share/licenses/{name}/{file}\", 0o644],\n"));
    }
    for (path, _) in own.iter().filter(|(_, text)| text.is_none()) {
        placed.push_str(&format!("    [\"{path}\", \"{path}\", 0o644],\n"));
    }
    // A JSON string is one of Rhai's too.
    let texts: String = own
        .iter()
        .filter_map(|(path, text)| Some(format!("    [\"{path}\", {}],\n", Value::from(text.as_deref()?))))
        .collect();
    let (texts, put) = match texts.is_empty() {
        true => (String::new(), ""),
        false => (
            format!("const OWN = [\n{texts}];\n"),
            "    for file in OWN { put(out, file[0], file[1], 0o644); }\n",
        ),
    };
    let what = if own.is_empty() { "programs" } else { "programs and changed files" };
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
        install: "Replaces the {what} of {name} in the system.",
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
{texts}fn build(src, out) {{
    for file in PLACED {{
        let from = join_path(src.{libc}, file[0]);
        if !is_file(from) {{ throw "the archive lacks " + file[0]; }}
        let dest = join_path(out, file[1]);
        mkdir(dirname(dest));
        copy_file(from, dest);
        target_mode(out, file[1], file[2]);
    }}
{put}}}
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
