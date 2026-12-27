//! `release app-update`: a newer Firefox, one of the system's own tools (`tool_update`) or one of
//! our programs that is a group (`group_update`), for the release that is published now, signed
//! inside its channel file (`app_updates` in `channels/<os>/stable.json`). Design:
//! docs/release-engineering.md, sections 4 and 8 (items 7 to 9).
//!
//! The update must fit the published release, not this tree: everything is compared with the
//! locks, pins and recipes of the commits that release names.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::signer::{self, Signing};
use super::status::{self, Refresh};
use super::{SIGNING_FLAGS, SIGNING_VALUED, flag, group_update, option, step, time, tool_update};
use crate::cli::Distro;
use crate::tasks::{apk_lock, base, groups, mirror, package_scripts};
use distro_contract::profile::PackageBackend;

/// What an app update may change besides the tools of `tool_update` and the groups of
/// `group_update` (the owner, 2026-12-21). recupdate and Recipe have the same names and ignore every other one.
const NAMES: [&str; 1] = ["firefox"];
/// The distribution packages that are Firefox: AcornOS pins Alpine's `firefox-esr` under the
/// recipe name `firefox`; releases before that pin `firefox`.
const PACKAGES: [&str; 2] = ["firefox-esr", "firefox"];
/// recupdate reads no larger channel file, and no larger file in it.
const CHANNEL_LIMIT: usize = 64 * 1024;
const FILE_LIMIT: usize = 32 * 1024;

/// One of our own programs.
#[derive(Clone, Copy)]
enum Ours {
    Tool(&'static tool_update::Tool),
    Group(&'static group_update::Group),
}

impl Ours {
    fn named(name: &str) -> Option<Self> {
        tool_update::named(name).map(Self::Tool).or_else(|| group_update::named(name).map(Self::Group))
    }

    fn name(self) -> &'static str {
        match self {
            Self::Tool(tool) => tool.name,
            Self::Group(group) => group.name,
        }
    }
}

/// The source tree of a published release: its variants, locks and recipes.
struct Tree {
    dir: tempfile::TempDir,
    bundle: distro_contract::Variant,
}

/// A downloaded, checked package.
struct Build {
    /// The distribution package it is a build of.
    package: &'static str,
    /// `version-release`, as in its file name.
    evr: String,
    /// The program's own version.
    version: String,
    url: String,
    sha256: String,
    license: String,
    file: PathBuf,
}

pub fn run(args: &[String]) -> Result<()> {
    let mut valued = vec!["--package", "--notes", "--prepare", "--signatures", "--from-serial", "--leave-out"];
    valued.extend(SIGNING_VALUED);
    let mut flags = vec!["--dry-run", "--recipe-from-tree", "--works-with-release-ginux"];
    flags.extend(SIGNING_FLAGS);
    let (positional, options) = super::parse(args, &valued, &flags)?;
    let [distro, name] = positional.as_slice() else {
        bail!("app-update needs a distro and firefox or one of our programs\n\n{}", super::USAGE);
    };
    let ours = Ours::named(name);
    let all = || {
        let ours = tool_update::TOOLS.iter().map(|tool| tool.name).chain(group_update::GROUPS.iter().map(|group| group.name));
        NAMES.into_iter().chain(ours).collect::<Vec<_>>().join(", ")
    };
    ensure!(ours.is_some() || NAMES.contains(&name.as_str()), "{name} changes only with a system release; app updates are for {}", all());
    let name: &str = ours.map_or(name.as_str(), |ours| ours.name());
    let firefox_only: &[&str] = &["--package", "--recipe-from-tree"];
    for other in if ours.is_some() { firefox_only } else { &["--from-serial", "--works-with-release-ginux", "--leave-out"] } {
        ensure!(!flag(&options, other), "{other} is not for {name}");
    }
    let said = tool_update::Said {
        ginux_checked: flag(&options, "--works-with-release-ginux"),
        left_out: option(&options, "--leave-out").map(|list| list.split(',').collect()).unwrap_or_default(),
    };
    let from = option(&options, "--from-serial").map(str::parse::<u64>).transpose().context("--from-serial takes a serial")?;
    let root = crate::util::repo::repo_root()?;
    let distro = Distro::load(distro)?;
    let os = distro_contract::load(&root, distro.id())?.contract.identity.os_id;
    let prepare = option(&options, "--prepare").map(PathBuf::from);
    let signatures = option(&options, "--signatures").map(PathBuf::from);
    ensure!(!(prepare.is_some() && signatures.is_some()), "--prepare and --signatures are two separate runs");
    let notes = option(&options, "--notes").unwrap_or("");
    ensure!(
        notes.is_empty() || (notes.starts_with("https://") && notes.len() <= 512 && notes.bytes().all(|b| b.is_ascii_graphic())),
        "--notes takes an https address"
    );
    let scratch = tempfile::tempdir()?;
    let folder = prepare.clone().or(signatures.clone()).unwrap_or_else(|| scratch.path().to_owned());
    let checked = step("current", status::check_current(&root, &os, &folder));

    let signing = if let Some(dir) = &signatures {
        step(
            "signatures",
            (|| {
                super::check_sums(dir)?;
                let (_, prepared) = checked.prepared()?;
                let current = &checked.current.manifest;
                ensure!(
                    status::release_manifest(&prepared) == status::release_manifest(current)
                        && number(&prepared) == number(current) + 1,
                    "{} was not prepared from the channel that is published now; prepare and sign again",
                    checked.file.display()
                );
                Ok(())
            })(),
        );
        None
    } else {
        let bytes = match ours {
            Some(ours) => channel_with_ours(&root, &distro, ours, &checked, notes, from, &said)?,
            None => channel_with_update(&root, &distro, name, &checked, notes, flag(&options, "--recipe-from-tree"), option(&options, "--package"))?,
        };
        if flag(&options, "--dry-run") {
            let channel: Value = serde_json::from_slice(&bytes)?;
            println!("dry run: nothing was signed or published. The channel of {os} would carry\n  {}", summary(&channel));
            for kind in ["rhai", "pins"] {
                if let Some(text) = text_of(&channel, name, kind) {
                    println!("{name}.{kind}:\n{text}");
                }
            }
            return Ok(());
        }
        fs::create_dir_all(checked.file.parent().unwrap())?;
        fs::write(&checked.file, &bytes)?;
        if prepare.is_some() {
            super::write_sums(&folder, &[&format!("{os}/stable.json")])?;
            println!(
                "prepared in {}. On the offline machine run\n  levitate-release-key sign KEY.age {}\nthen bring the folder \
                 back and run\n  cargo xtask release app-update {} {name} --signatures {}",
                folder.display(),
                checked.file.display(),
                distro.id(),
                folder.display()
            );
            return Ok(());
        }
        let signing = step("signer", Signing::from_options(&options));
        step("sign", signing.sign(std::slice::from_ref(&checked.file)).map(|_| ()));
        Some(signing)
    };
    let checked = [checked];
    status::verify(&root, &checked);
    // Before the channel names it: Alpine drops a build as soon as the next one is out, and
    // Recipe then takes the file from the mirror.
    step(
        "mirror",
        (|| {
            let channel: Value = serde_json::from_slice(&fs::read(&checked[0].file)?)?;
            if ours.is_some() {
                let recipe = text_of(&channel, name, "rhai").context("the channel file has no recipe")?;
                // A group's recipe can name the archives of two systems.
                let (url, sha256) = group_update::archive_of(recipe, &format!("-{}.tar.gz", distro.id()))
                    .or_else(|| group_update::archive_of(recipe, ".tar.gz"))
                    .context("the recipe names no archive")?;
                return mirror::hold(&root, url, sha256);
            }
            let backend = distro_contract::load(&root, distro.id())?.contract.profile.packages;
            let pins = text_of(&channel, name, "pins").context("the channel file has no pins")?;
            let line = groups::pin_line(pins, backend, package_of(pins, backend)?).context("the pins have no such package")?;
            let fields: Vec<&str> = line.split(' ').collect();
            ensure!(fields.len() >= 5, "not a pin line: {line}");
            mirror::hold(&root, fields[4], fields[1])
        })(),
    );
    step("token", signer::use_publish_token(&options, signing.as_ref()));
    status::push(&root, &checked, &format!("{name} update for"))
}

/// Everything up to the bytes to sign, for one of our own programs.
fn channel_with_ours(
    root: &Path,
    distro: &Distro,
    ours: Ours,
    checked: &Refresh,
    notes: &str,
    from: Option<u64>,
    said: &tool_update::Said<'_>,
) -> Result<Vec<u8>> {
    let current = &checked.current.manifest;
    let from = from.unwrap_or(checked.current.serial());
    let name = ours.name();
    let update = match ours {
        Ours::Tool(tool) => {
            let updates = updates_of(current);
            let now = updates.iter().find(|app| app["name"] == json!(name)).and_then(|app| app["app_version"].as_str());
            step("tool", tool_update::prepare(root, distro, tool, current, now, from, said))
        }
        Ours::Group(group) => step("group", group_update::prepare(root, distro, group, current, from, said)),
    };
    eprintln!("[info] {name} {} from {} ({})", update.version, update.url, update.sha256);
    Ok(step("channel size", with_app(current, name, notes, &update, Some(from))))
}

/// The channel `current` with this app update in it, in place of an earlier one of `name`. One
/// that 1.3 cannot take leaves an earlier one that it can.
fn with_app(current: &Value, name: &str, notes: &str, update: &tool_update::Update, min_serial: Option<u64>) -> Result<Vec<u8>> {
    let kept = |list: &str| -> Vec<Value> {
        current["app_updates"][list].as_array().into_iter().flatten().filter(|app| app["name"] != json!(name)).cloned().collect()
    };
    let (mut apps, mut more) = (kept("apps"), kept("more"));
    if update.more {
        apps = current["app_updates"]["apps"].as_array().cloned().unwrap_or_default();
    }
    let mut files = vec![json!({ "path": format!("{name}.rhai"), "text": update.recipe })];
    if let Some(pins) = &update.pins {
        files.push(json!({ "path": format!("{name}.pins"), "text": pins }));
    }
    let mut app = json!({
        "name": name,
        "app_version": update.version,
        "date": time::format(time::now())[..10],
        "notes": notes,
        "files": files,
    });
    if let Some(version) = &update.package {
        app["version"] = json!(version);
    }
    if let Some(serial) = min_serial {
        app["min_serial"] = json!(serial);
    }
    if update.more { &mut more } else { &mut apps }.push(app);
    let mut channel = super::channel_copy(current, &super::new_channel_object())?;
    channel["app_updates"] = json!({ "number": number(current) + 1, "apps": apps });
    if !more.is_empty() {
        channel["app_updates"]["more"] = json!(more);
    }
    let bytes = super::manifest_bytes(&channel)?;
    ensure!(
        bytes.len() <= CHANNEL_LIMIT && update.recipe.len() <= FILE_LIMIT && update.pins.as_ref().is_none_or(|pins| pins.len() <= FILE_LIMIT),
        "the channel file would be {} bytes; installed systems read at most {CHANNEL_LIMIT}, and {FILE_LIMIT} for each file in it",
        bytes.len()
    );
    eprintln!("[info] the channel file is {} of {CHANNEL_LIMIT} bytes", bytes.len());
    Ok(bytes)
}

/// Everything up to the bytes to sign, for Firefox.
fn channel_with_update(
    root: &Path,
    distro: &Distro,
    name: &str,
    checked: &Refresh,
    notes: &str,
    recipe_from_tree: bool,
    package: Option<&str>,
) -> Result<Vec<u8>> {
    let current = &checked.current.manifest;
    let tree = step("release tree", release_tree(root, distro, current));
    let backend = tree.bundle.contract.profile.packages;
    let recipes = tree.dir.path().join("recipes");
    let (recipe, pins) = step(
        "recipe now",
        (|| {
            // The second update of a release goes on from the first.
            let read = |kind: &str| match text_of(current, name, kind) {
                Some(text) => Ok(text.to_owned()),
                None => {
                    let path = recipes.join(format!("{name}.{kind}"));
                    fs::read_to_string(&path).with_context(|| format!("the release has no recipes/{name}.{kind}"))
                }
            };
            let recipe = if recipe_from_tree {
                eprintln!("[warn] this tree's {name}.rhai must run with the published release's Recipe; try it on that release");
                fs::read_to_string(root.join("recipes").join(format!("{name}.rhai")))?
            } else {
                read("rhai")?
            };
            Ok((recipe, read("pins")?))
        })(),
    );
    let package_name = step("package name", package_of(&pins, backend));
    if recipe_from_tree {
        // A recipe installs the one package its own pins name.
        step(
            "tree recipe",
            (|| {
                let ours = package_of(&fs::read_to_string(root.join("recipes").join(format!("{name}.pins")))?, backend)?;
                ensure!(
                    ours == package_name,
                    "this tree's {name}.rhai installs {ours}, and the published release has {package_name}; leave out --recipe-from-tree"
                );
                Ok(())
            })(),
        );
    }
    let now = step("installed version", pinned_evr(&pins, backend, package_name).context("the pins name no build of it"));
    let tools = tempfile::tempdir()?;
    let build = step("package", find(root, &tree, package_name, &now, package, tools.path()));
    eprintln!("[info] {package_name} {now} -> {} ({})", build.evr, build.url);
    step(
        "scripts",
        package_scripts::gate_one(
            root,
            distro,
            backend,
            package_scripts::Package { name: package_name.to_owned(), layer: base::Layer::Desktop, file: build.file.clone() },
        ),
    );
    step("requirements", requirements(root, &tree, distro, name, &build, tools.path()));
    let today = time::format(time::now())[..10].to_owned();
    let pins = step("pins", render(&pins, backend, name, &build, &today));
    step(
        "recipe",
        (|| {
            fs::write(recipes.join(format!("{name}.rhai")), &recipe)?;
            fs::write(recipes.join(format!("{name}.pins")), &pins)?;
            let bin = crate::util::repo::cargo_bin(root, "levitate-recipe", "recipe")?;
            let out = Command::new(bin)
                .arg("info")
                .arg(recipes.join(format!("{name}.rhai")))
                .env_remove("GINUX_BIN")
                .env_remove("GINUX_ROOT")
                .env_remove("RECIPE_WORKER_BIN")
                .output()
                .context("running recipe info")?;
            ensure!(out.status.success(), "Recipe does not read the recipe: {}", String::from_utf8_lossy(&out.stderr).trim());
            Ok(())
        })(),
    );
    let update = tool_update::Update {
        version: build.version,
        package: None,
        recipe,
        pins: Some(pins),
        url: build.url,
        sha256: build.sha256,
        more: false,
    };
    Ok(step("channel size", with_app(current, name, notes, &update, None)))
}

/// The app updates a channel file carries, each program once: `more` has the newer of the two.
pub fn updates_of(channel: &Value) -> Vec<&Value> {
    let list = |name: &str| channel["app_updates"][name].as_array().into_iter().flatten();
    let more: Vec<&Value> = list("more").collect();
    let apps = list("apps").filter(|app| !more.iter().any(|other| other["name"] == app["name"]));
    apps.chain(more.iter().copied()).collect()
}

fn number(channel: &Value) -> u64 {
    channel["app_updates"]["number"].as_u64().unwrap_or(0)
}

/// The text of `NAME.KIND` in the channel's app update of `name`.
pub fn text_of<'a>(channel: &'a Value, name: &str, kind: &str) -> Option<&'a str> {
    let app = updates_of(channel).into_iter().find(|app| app["name"] == json!(name))?;
    let file = format!("{name}.{kind}");
    app["files"].as_array()?.iter().find(|f| f["path"] == json!(file))?["text"].as_str()
}

/// The line `release status` prints.
pub fn summary(channel: &Value) -> String {
    let apps: Vec<String> = updates_of(channel)
        .iter()
        .map(|app| {
            let field = |name: &str| app[name].as_str().unwrap_or("?").to_owned();
            format!("{} {} ({})", field("name"), field("app_version"), field("date"))
        })
        .collect();
    match apps.is_empty() {
        true => "app updates: none".into(),
        false => format!("app updates: number {}, {}", number(channel), apps.join(", ")),
    }
}

/// `publish`'s step: no program with an app update goes back to an older build.
pub fn publish_gate(root: &Path, distro: &str, current: &Value, release: &Path, allow: bool) -> Result<()> {
    let backend = distro_contract::load(root, distro)?.contract.profile.packages;
    for app in updates_of(current) {
        let name = app["name"].as_str().context("the channel has an app update without a name")?;
        if let Some(ours) = Ours::named(name) {
            let updated = app["app_version"].as_str().with_context(|| format!("the app update of {name} has no version"))?;
            match ours {
                Ours::Tool(tool) => tool_update::publish_gate(root, tool, updated)?,
                Ours::Group(group) => group_update::publish_gate(root, group, updated)?,
            }
            continue;
        }
        let (package, updated) = text_of(current, name, "pins")
            .and_then(|pins| {
                let package = package_of(pins, backend).ok()?;
                Some((package, pinned_evr(pins, backend, package)?))
            })
            .with_context(|| format!("the channel's app update of {name} pins no build"))?;
        let archive = release.join("recipes.tar.zst");
        let out = Command::new("tar")
            .args(["--zstd", "--wildcards", "--no-anchored", "-xOf"])
            .arg(&archive)
            .arg(format!("{name}.pins"))
            .output()
            .context("running tar")?;
        ensure!(out.status.success(), "{} has no {name}.pins", archive.display());
        let pins = String::from_utf8_lossy(&out.stdout);
        let ours_package = package_of(&pins, backend).with_context(|| format!("{name}.pins in {}", archive.display()))?;
        let ours = pinned_evr(&pins, backend, ours_package)
            .with_context(|| format!("{name}.pins in {} pins no build", archive.display()))?;
        if ours_package != package {
            println!(
                "[info] {name}: this release has {ours_package} {ours}, the signed update is {package} {updated}; \
                 different packages, so their versions are not compared"
            );
            continue;
        }
        if order(backend, &ours, &updated) != Ordering::Less {
            continue;
        }
        let text = format!("this release has {name} {ours}, and systems already have the signed update {updated}");
        ensure!(
            allow,
            "{text}; take the newer build into the release (cargo xtask base lock and base groups), or publish the older one on \
             purpose with --allow-older-apps"
        );
        eprintln!("[warn] {text}; it goes back because of --allow-older-apps");
    }
    Ok(())
}

/// Write `commit`'s `paths` (all without any) of the repository `repo` into `dir`.
fn export(repo: &Path, commit: &str, paths: &[&str], dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    let tar = dir.join(".export.tar");
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["archive", "--format=tar", "-o"])
        .arg(&tar)
        .arg(commit)
        .args(paths)
        .output()
        .context("running git archive")?;
    ensure!(
        out.status.success(),
        "{} does not have the release's commit {commit}; run git -C {} fetch --all, then this again\n{}",
        repo.display(),
        repo.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    );
    let status = Command::new("tar").arg("-xf").arg(&tar).arg("-C").arg(dir).status().context("running tar")?;
    ensure!(status.success(), "unpacking the tree of {commit} failed");
    fs::remove_file(&tar)?;
    Ok(())
}

fn release_tree(root: &Path, distro: &Distro, manifest: &Value) -> Result<Tree> {
    let source = &manifest["source"];
    let hash = |value: &Value, what: &str| -> Result<String> {
        value
            .as_str()
            .filter(|c| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(str::to_owned)
            .with_context(|| format!("the published release names no {what} commit"))
    };
    ensure!(source["dirty"] != json!(true), "the published release was built from uncommitted source, so its locks are not known");
    let dir = tempfile::tempdir()?;
    export(root, &hash(&source["commit"], "source")?, &["distro"], dir.path())?;
    let builder = "distro/builder";
    export(&root.join(builder), &hash(&source["submodules"][builder], builder)?, &["os-recipes"], &dir.path().join(builder))?;
    export(&root.join("recipes"), &hash(&manifest["recipes"]["revision"], "recipes")?, &[], &dir.path().join("recipes"))?;
    let bundle = distro_contract::load(dir.path(), distro.id()).context("reading the published release's distro.toml")?;
    Ok(Tree { dir, bundle })
}

/// The package a pins file pins for this backend.
fn package_of(pins: &str, backend: PackageBackend) -> Result<&'static str> {
    let found: Vec<&str> = PACKAGES.into_iter().filter(|p| groups::pin_line(pins, backend, p).is_some()).collect();
    match found[..] {
        [package] => Ok(package),
        [] => bail!("the pins have none of {}", PACKAGES.join(", ")),
        _ => bail!("the pins have both {}", found.join(" and ")),
    }
}

/// The build a pins file names, `version-release` from its file name.
fn pinned_evr(pins: &str, backend: PackageBackend, name: &str) -> Option<String> {
    let line = groups::pin_line(pins, backend, name)?;
    evr_of(line.split(' ').nth(4)?, backend, name)
}

fn evr_of(url: &str, backend: PackageBackend, name: &str) -> Option<String> {
    let file = url.rsplit('/').next()?.strip_prefix(name)?.strip_prefix('-')?;
    let end = match backend {
        PackageBackend::Rpm => ".x86_64.rpm",
        PackageBackend::Apk => ".apk",
    };
    file.strip_suffix(end).map(str::to_owned)
}

/// The distribution's own version order.
fn order(backend: PackageBackend, a: &str, b: &str) -> Ordering {
    match backend {
        PackageBackend::Rpm => {
            let split = |evr: &str| evr.rsplit_once('-').map_or((evr.to_owned(), String::new()), |(v, r)| (v.into(), r.into()));
            let ((av, ar), (bv, br)) = (split(a), split(b));
            base::rpmvercmp(&av, &bv).then_with(|| base::rpmvercmp(&ar, &br))
        }
        PackageBackend::Apk => apk_lock::version_key(a).cmp(&apk_lock::version_key(b)),
    }
}

/// Find, download and check the package: newer than `now`, from the release's own distribution
/// and signed by its key. `tools` gets Alpine's static apk.
fn find(root: &Path, tree: &Tree, name: &'static str, now: &str, given: Option<&str>, tools: &Path) -> Result<Build> {
    let backend = tree.bundle.contract.profile.packages;
    let source = &tree.bundle.contract.sources.rootfs_source.base;
    let release = &source.release;
    let cache = base::cache_dir(root, source.upstream(backend), release);
    let key = tree.bundle.path(&source.signing_key);
    // The hosts and folders the recipe may download from, and no other build than a signed one.
    let place = match backend {
        PackageBackend::Rpm => format!("{}/{name}/", base::KOJI),
        PackageBackend::Apk => format!("{}/{release}/", apk_lock::MIRROR),
    };
    let (url, listed) = match (given, backend) {
        (Some(url), _) => (url.to_owned(), None),
        (None, PackageBackend::Rpm) => {
            let mut newest = BTreeMap::new();
            let repo = format!("{}/updates/{release}/Everything/x86_64/", base::MIRROR);
            eprintln!("[info] reading {repo}");
            base::primary_index(&repo, &mut newest)?;
            let rpm = newest
                .remove(name)
                .with_context(|| format!("Fedora {release}'s stable updates have no {name}; name a build with --package URL"))?;
            (rpm.url, Some(rpm.sha256))
        }
        (None, PackageBackend::Apk) => (apk_lock::newest(release, name)?.1, None),
    };
    let signed = format!("/data/signed/{}/x86_64/", base::KOJI_KEY);
    ensure!(
        url.starts_with(&place)
            && !url.contains("..")
            && url.bytes().all(|b| b.is_ascii_graphic())
            && (backend == PackageBackend::Apk || url.contains(&signed)),
        "{url} is not a build an update may take: it must be under {place}{}",
        if backend == PackageBackend::Rpm { format!("VERSION/RELEASE{signed}") } else { String::new() }
    );
    let evr = evr_of(&url, backend, name).with_context(|| format!("{url} does not name an x86_64 build of {name}"))?;
    ensure!(
        order(backend, &evr, now) == Ordering::Greater,
        "{name} {evr} is not newer than {now}, which systems have; there is nothing to publish{}",
        if given.is_none() { " (a build that is not in the stable repository yet: --package URL)" } else { "" }
    );
    fs::create_dir_all(&cache)?;
    let file = cache.join(url.rsplit('/').next().unwrap_or(&url));
    if let Some(sha256) = &listed {
        base::fetch_verified(&cache, &url, sha256)?;
    } else if !file.is_file() {
        let partial = file.with_extension("part");
        base::curl(&url, &partial).with_context(|| match backend {
            PackageBackend::Rpm => "Koji has no signed copy of that build; Fedora signs a build when its update enters testing",
            PackageBackend::Apk => "Alpine does not have that build",
        })?;
        fs::rename(&partial, &file)?;
    }
    let sha256 = base::sha256_file(&file)?;
    let header = match backend {
        PackageBackend::Rpm => {
            base::check_signatures(&key, std::slice::from_ref(&file))?;
            let out = Command::new("rpm")
                .args(["-qp", "--nosignature", "--qf", "%{NAME}\t%{VERSION}-%{RELEASE}\t%{ARCH}\t%{VERSION}\t%{LICENSE}"])
                .arg(&file)
                .output()
                .context("running rpm -qp")?;
            ensure!(out.status.success(), "rpm -qp failed: {}", String::from_utf8_lossy(&out.stderr).trim());
            String::from_utf8_lossy(&out.stdout).into_owned()
        }
        PackageBackend::Apk => {
            let keys = key.parent().context("the signing key has no folder")?.canonicalize()?;
            let mirror = format!("{}/{release}", apk_lock::MIRROR);
            let (_, tools_url) = apk_lock::newest(release, "apk-tools-static")?;
            let apk = cache.join(tools_url.rsplit('/').next().unwrap_or(&tools_url));
            if !apk.is_file() {
                base::curl(&tools_url, &apk)?;
            }
            let downloads = [(tools_url, String::new(), apk), (url.clone(), sha256.clone(), file.clone())];
            apk_lock::verify(&keys, tools, &mirror, &downloads)?;
            let out = Command::new("tar").arg("-xzOf").arg(&file).arg(".PKGINFO").output().context("running tar")?;
            let info = String::from_utf8_lossy(&out.stdout).into_owned();
            let field = |key: &str| info.lines().filter_map(|l| l.split_once(" = ")).find(|f| f.0 == key).map_or("", |f| f.1);
            let full = field("pkgver");
            let version = full.rsplit_once("-r").map_or(full, |(v, _)| v);
            format!("{}\t{full}\t{}\t{version}\t{}", field("pkgname"), field("arch"), field("license"))
        }
    };
    let fields: Vec<&str> = header.split('\t').collect();
    ensure!(
        fields.len() == 5 && fields[0] == name && fields[1] == evr && fields[2] == "x86_64",
        "{} holds {header:?}, not {name} {evr}",
        file.display()
    );
    Ok(Build { package: name, version: fields[3].to_owned(), license: fields[4].to_owned(), evr, url, sha256, file })
}

/// Every requirement of the build is met by packages each system of the release with `name` has
/// (its base, and what the group and the groups it depends on pin). The distribution's own
/// package manager answers, with versions and symbol versions, over those packages alone.
fn requirements(root: &Path, tree: &Tree, distro: &Distro, name: &str, build: &Build, tools: &Path) -> Result<()> {
    let backend = tree.bundle.contract.profile.packages;
    let source = &tree.bundle.contract.sources.rootfs_source.base;
    let cache = base::cache_dir(root, source.upstream(backend), &source.release);
    let mut files = Vec::new();
    for row in groups::rows_with(tree.dir.path(), &tree.bundle, distro, name)? {
        if row.name == build.package {
            continue;
        }
        let file = cache.join(row.url.rsplit('/').next().unwrap_or(&row.url));
        if !file.is_file() || base::sha256_file(&file)? != row.sha256 {
            // Upstream may have dropped a build the release still pins.
            let urls = [row.url.clone(), mirror::object_url(mirror::BASE, &row.sha256)];
            ensure!(mirror::fetch_checked(&urls, &row.sha256, &file)?, "{} of the release is neither upstream nor in the mirror", row.nv);
        }
        files.push(file);
    }
    eprintln!("[info] checking against {} packages of the release", files.len());
    let state = tempfile::tempdir()?;
    let advice = "it needs something the published release does not have, so it can only come with a system release";
    match backend {
        PackageBackend::Rpm => {
            let rpm = || {
                let mut rpm = Command::new("rpm");
                rpm.env("LC_ALL", "C").arg("--dbpath").arg(state.path());
                rpm.args(["--noplugins", "--nosignature", "--ignoresize", "--noscripts", "--notriggers", "-U"]);
                rpm
            };
            let out = rpm().args(["--justdb", "--nodeps", "--force"]).args(&files).output().context("running rpm")?;
            ensure!(out.status.success(), "rpm could not record the release's packages:\n{}", String::from_utf8_lossy(&out.stderr));
            let out = rpm().arg("--test").arg(&build.file).output().context("running rpm --test")?;
            let text = String::from_utf8_lossy(&out.stderr);
            // What the image supplies without a package.
            let assumed = base::assumed_capabilities(&tree.bundle.contract);
            let met = |line: &str| {
                let need = line.trim().split(" is needed by ").next().unwrap_or("");
                assumed.iter().any(|a| need == a || need.starts_with(&format!("{a} ")))
            };
            let heading = "error: Failed dependencies:";
            let bad: Vec<&str> = text.lines().filter(|l| *l != heading && !l.starts_with("warning:") && !met(l)).collect();
            ensure!(bad.is_empty(), "{name} {} does not fit: {advice}\n{}", build.evr, bad.join("\n"));
            ensure!(out.status.success() || text.contains(heading), "rpm --test failed ({})", out.status);
        }
        PackageBackend::Apk => {
            // An empty system for apk to plan on.
            for file in ["lib/apk/db/installed", "etc/apk/world"] {
                let file = state.path().join(file);
                fs::create_dir_all(file.parent().unwrap())?;
                fs::write(file, "")?;
            }
            let out = Command::new(tools.join("sbin/apk.static"))
                .arg("--root")
                .arg(state.path())
                .args(["--arch", "x86_64", "--allow-untrusted", "--no-network", "--no-cache"])
                .args(["--repositories-file", "/dev/null", "add", "--usermode", "--simulate", "--quiet"])
                .args(&files)
                .arg(&build.file)
                .output()
                .context("running apk.static")?;
            ensure!(
                out.status.success(),
                "{name} {} does not fit: {advice}\n{}{}",
                build.evr,
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
    Ok(())
}

/// A group's version for an update made `today`, above `before`: the date, and for the second one
/// of a day a count, as in 2026.12.21.1.
pub fn dated_version(before: &str, today: &str) -> String {
    let numbers = |version: &str| version.split('.').map(|n| n.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let mut version = numbers(&today.replace('-', "."));
    if version <= numbers(before) {
        version = numbers(before);
        match version.get_mut(3) {
            Some(count) => *count += 1,
            None => version.push(1),
        }
    }
    let shown = version.iter().enumerate().map(|(i, n)| if i == 1 || i == 2 { format!("{n:02}") } else { n.to_string() });
    shown.collect::<Vec<_>>().join(".")
}

/// The pins with the new build in this distro's section and a version above the one before,
/// which is how Recipe and recupdate see that there is an update.
fn render(pins: &str, backend: PackageBackend, name: &str, build: &Build, today: &str) -> Result<String> {
    let package = build.package;
    let old = groups::pin_line(pins, backend, package).context("the pins have no such package")?;
    let var = old.split(' ').nth(3).unwrap_or("-");
    let license = build.license.split_whitespace().collect::<Vec<_>>().join(" ");
    let bytes = fs::metadata(&build.file)?.len();
    let new = format!("{package} {} {bytes} {var} {} {license}", build.sha256, build.url);
    let before = pins.lines().find_map(|l| l.strip_prefix("version ")).context("the pins have no version")?;
    let version = dated_version(before, today);
    let mut replaced = 0;
    let lines: Vec<String> = pins
        .lines()
        .enumerate()
        .map(|(at, line)| {
            if at == 0 {
                format!("# {name}.pins: written by `cargo xtask release app-update`; do not edit.")
            } else if line.starts_with("version ") {
                format!("version {version}")
            } else if line == old {
                replaced += 1;
                new.clone()
            } else {
                line.to_owned()
            }
        })
        .collect();
    ensure!(replaced == 1, "the pins name {package}'s build {replaced} times");
    Ok(lines.join("\n") + "\n")
}
