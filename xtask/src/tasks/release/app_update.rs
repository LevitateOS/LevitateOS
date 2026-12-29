//! `release app-update`: a newer Firefox or one of our own programs (`own_update`), between two
//! system releases, through the signed list of program updates (`programs`). Design:
//! docs/release-engineering.md, sections 4, 8 and 10.
//!
//! The update must fit the published release, not this tree: everything is compared with the
//! packages, locks and pins that release has.

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::own_update::{self, Package, Update};
use super::programs::{self, List};
use super::remote::{self, Clone};
use super::signer::{self, Signing};
use super::status::{self, Refresh};
use super::{SIGNING_FLAGS, SIGNING_VALUED, flag, option, step, time};
use crate::cli::Distro;
use crate::tasks::{apk_lock, base, groups, mirror, package_scripts};
use distro_contract::profile::PackageBackend;

/// The one program of the distribution that gets updates between two releases (the owner,
/// 2026-12-21).
const FIREFOX: &str = "firefox";
/// The distribution packages that are Firefox: AcornOS pins Alpine's `firefox-esr` under the
/// recipe name `firefox`; releases before that pin `firefox`.
const PACKAGES: [&str; 2] = ["firefox-esr", "firefox"];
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
    url: String,
    sha256: String,
    license: String,
    file: PathBuf,
}

pub fn run(args: &[String]) -> Result<()> {
    let mut valued = vec!["--package", "--notes", "--prepare", "--signatures", "--from-serial", "--ginux-tried-on"];
    valued.extend(SIGNING_VALUED);
    let mut flags = vec!["--dry-run", "--recipe-from-tree"];
    flags.extend(SIGNING_FLAGS);
    let (positional, options) = super::parse(args, &valued, &flags)?;
    let [distro, name] = positional.as_slice() else {
        bail!("app-update needs a distro and firefox or one of our programs\n\n{}", super::USAGE);
    };
    let own = own_update::named(name);
    ensure!(
        own.is_some() || name == FIREFOX,
        "{name} changes only with a system release; program updates are for {FIREFOX}, {}",
        own_update::names().join(", ")
    );
    let name: &str = own.as_ref().map_or(name.as_str(), |own| own.name);
    let firefox_only: &[&str] = &["--package", "--recipe-from-tree"];
    for other in if own.is_some() { firefox_only } else { &["--from-serial", "--ginux-tried-on"] } {
        ensure!(!flag(&options, other), "{other} is not for {name}");
    }
    let serial = |name: &str| option(&options, name).map(str::parse::<u64>).transpose().with_context(|| format!("{name} takes a serial"));
    let (from, tried) = (serial("--from-serial")?, serial("--ginux-tried-on")?);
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
    let folder = prepare.clone().or(signatures.clone()).unwrap_or_else(|| scratch.path().join("out"));
    let checked = step("current", status::check_current(&root, &os, &folder));
    let list = step(
        "list",
        checked.list.clone().with_context(|| {
            format!("{} has no {}; the first one comes with a release (`release publish`)", remote::REPO, programs::path(&os))
        }),
    );
    let file = programs::file_in(&folder, &os);
    let kept = folder.join("releases");

    let signing = if let Some(dir) = &signatures {
        step(
            "signatures",
            (|| {
                super::check_sums(dir)?;
                let prepared: Value = serde_json::from_slice(&fs::read(&file)?)?;
                let entry = prepared["recipes"].as_array().into_iter().flatten().find(|entry| entry["name"] == json!(name));
                let entry = entry.with_context(|| format!("{} does not have {name}", file.display()))?.clone();
                let clone = Clone::at(kept.clone())?;
                programs::has_files(&clone, &os, &entry)?;
                let fresh = programs::next(&root, &os, Some(&list), checked.current.serial(), &clone.head()?, Some(entry))?;
                programs::prepared(&file, fresh).map(|_| ())
            })(),
        );
        None
    } else {
        let work = scratch.path().join("work");
        fs::create_dir_all(&work)?;
        let (update, entry) = match &own {
            Some(own) => {
                let from = from.unwrap_or(checked.current.serial());
                step("program", own_update::prepare(&root, &distro, own, &checked.current.manifest, &list, from, tried, notes, &work))
            }
            None => {
                let (from_tree, package) = (flag(&options, "--recipe-from-tree"), option(&options, "--package"));
                firefox(&root, &distro, &checked, &list, notes, from_tree, package, &work)?
            }
        };
        if flag(&options, "--dry-run") {
            println!("dry run: nothing was signed or published. The list of {os} would get\n{}", serde_json::to_string_pretty(&entry)?);
            println!("{name}.rhai:\n{}", update.recipe);
            if let Some(pins) = &update.pins {
                println!("{name}.pins:\n{pins}");
            }
            return Ok(());
        }
        fs::create_dir_all(&folder)?;
        ensure!(!kept.exists(), "{} exists; prepare in a new folder", kept.display());
        step(
            "list to sign",
            (|| {
                let clone = Clone::keep(kept.clone())?;
                let place = clone.dir.join(programs::folder(&os));
                fs::create_dir_all(&place)?;
                fs::write(place.join(format!("{name}.rhai")), &update.recipe)?;
                if let Some(pins) = &update.pins {
                    fs::write(place.join(format!("{name}.pins")), pins)?;
                }
                clone.commit(&["channels"], &format!("{name} {} for {os}: its recipe", entry["version"].as_str().unwrap_or("")))?;
                programs::has_files(&clone, &os, &entry)?;
                let next = programs::next(&root, &os, Some(&list), checked.current.serial(), &clone.head()?, Some(entry))?;
                fs::create_dir_all(file.parent().context("no folder")?)?;
                fs::write(&file, programs::bytes(&next)?)?;
                if let Some(archive) = &update.archive {
                    let to = folder.join(ARCHIVES);
                    fs::create_dir_all(&to)?;
                    fs::copy(archive, to.join(archive.file_name().context("no file name")?))?;
                }
                Ok(())
            })(),
        );
        if prepare.is_some() {
            super::write_sums(&folder, &[&format!("{os}/{}", programs::FILE)])?;
            println!(
                "prepared in {}. On the offline machine run\n  levitate-release-key sign KEY.age {}\nthen bring the folder \
                 back and run\n  cargo xtask release app-update {} {name} --signatures {}",
                folder.display(),
                file.display(),
                distro.id(),
                folder.display()
            );
            return Ok(());
        }
        let signing = step("signer", Signing::from_options(&options));
        step("sign", signing.sign(std::slice::from_ref(&file)).map(|_| ()));
        Some(signing)
    };
    step("verify", status::verify_list(&root, &checked, &file));
    // Before the list names it. Alpine drops a build as soon as the next one is out, and Recipe
    // then takes the file from the mirror. Both writes are of the everyday gh login.
    step(
        "archive",
        (|| {
            let clone = Clone::at(kept.clone())?;
            let place = clone.dir.join(programs::folder(&os));
            let (url, sha256) = if own.is_some() {
                let recipe = fs::read_to_string(place.join(format!("{name}.rhai")))?;
                // An app's or a group's recipe can name the archives of two systems.
                let found = own_update::archive_of(&recipe, &format!("-{}.tar.gz", distro.id()))
                    .or_else(|| own_update::filled_archive(&recipe))
                    .or_else(|| own_update::archive_of(&recipe, ".tar.gz"))
                    .context("the recipe names no archive")?;
                (found.0.to_owned(), found.1.to_owned())
            } else {
                let pins = fs::read_to_string(place.join(format!("{name}.pins")))?;
                let backend = distro_contract::load(&root, distro.id())?.contract.profile.packages;
                let line = groups::pin_line(&pins, backend, package_of(&pins, backend)?).context("the pins have no such package")?;
                let fields: Vec<&str> = line.split(' ').collect();
                ensure!(fields.len() >= 5, "not a pin line: {line}");
                (fields[4].to_owned(), fields[1].to_owned())
            };
            programs::upload_archive(&url, &sha256, &folder.join(ARCHIVES))?;
            mirror::hold(&root, &url, &sha256)
        })(),
    );
    step("token", signer::use_publish_token(&options, signing.as_ref()));
    step(
        "publish",
        (|| {
            let clone = Clone::at(kept.clone())?;
            programs::put(&clone, &os, &file)?;
            clone.commit_and_push(&["channels"], &format!("{name} update for {os}")).map(|_| ())
        })(),
    );
    let bytes = fs::read(&file)?;
    step("read back", programs::read_back(&root, &os, &bytes));
    let list: Value = serde_json::from_slice(&bytes)?;
    println!("{name} update for {os} done: list number {}, expires {}", list["number"], list["expires"].as_str().unwrap_or(""));
    Ok(())
}

/// The folder of the archives that are not uploaded yet, beside the list to sign.
const ARCHIVES: &str = "archives";

/// A newer Firefox for the newest release, with its entry in the list.
#[allow(clippy::too_many_arguments)]
fn firefox(
    root: &Path,
    distro: &Distro,
    checked: &Refresh,
    list: &List,
    notes: &str,
    recipe_from_tree: bool,
    package: Option<&str>,
    work: &Path,
) -> Result<(Update, Value)> {
    let name = FIREFOX;
    let current = &checked.current.manifest;
    let release = format!("{}-{}", checked.os, checked.current.serial());
    let tree = step("release tree", release_tree(root, distro, current));
    let backend = tree.bundle.contract.profile.packages;
    let recipes = work.join("recipes");
    let (released, before) = step(
        "recipe now",
        (|| {
            own_update::release_recipes(current, &recipes)?;
            let released = Package::released(&recipes, &release, name)?.with_context(|| format!("{release} has no {name}.rhai"))?;
            Ok((released, Package::listed(list, name)?))
        })(),
    );
    // The second update of a release goes on from the first.
    let now = match &before {
        Some(before) if own_update::newer(&step("version", before.version()), &step("version", released.version())) => before,
        _ => &released,
    };
    let recipe = if recipe_from_tree {
        eprintln!("[warn] this tree's {name}.rhai must run with the published release's Recipe; try it on that release");
        step("tree recipe", fs::read_to_string(root.join("recipes").join(format!("{name}.rhai"))).map_err(Into::into))
    } else {
        now.recipe.clone()
    };
    let pins = step("pins now", now.pins.clone().with_context(|| format!("{} has no {name}.pins", now.of)));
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
    let evr = step("installed version", pinned_evr(&pins, backend, package_name).context("the pins name no build of it"));
    let tools = tempfile::tempdir()?;
    let build = step("package", find(root, &tree, package_name, &evr, package, tools.path()));
    eprintln!("[info] {package_name} {evr} -> {} ({})", build.evr, build.url);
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
    let mut update = Update {
        name: name.to_owned(),
        recipe,
        pins: Some(pins),
        min_serial: checked.current.serial(),
        recipes,
        archive: Some(build.file.clone()),
    };
    let entry = step("recipe", own_update::entry(root, &update, notes));
    let id = &tree.bundle.contract.identity.os_id;
    step(
        "package before it",
        own_update::compare(root, id, backend, &update, &build.evr, &[released], before.as_ref(), list, None, work),
    );
    // The distribution has it.
    update.archive = None;
    Ok((update, entry))
}

/// `publish`'s step: no program goes back to an older version than systems were offered, by the
/// list or by the channel file of a release up to 1.3. `recipes` are the new release's.
pub fn publish_gate(root: &Path, distro: &str, channel: &Value, list: Option<&List>, recipes: &Path, allow: bool) -> Result<()> {
    let backend = distro_contract::load(root, distro)?.contract.profile.packages;
    for (name, updated) in programs::offered(channel, list) {
        let ours = Package::released(recipes, "this release", &name)?
            .with_context(|| format!("systems have the signed update {name} {updated}, and this release has no {name}.rhai"))?;
        if name != FIREFOX {
            let version = ours.version()?;
            ensure!(
                !own_update::newer(&updated, &version),
                "this release has {name} {version}, and systems already have the signed update {updated}; a release must not bring an older one"
            );
            continue;
        }
        let app = ["apps", "more"].iter().flat_map(|list| channel["app_updates"][*list].as_array().into_iter().flatten());
        let old = app.filter(|app| app["name"] == json!(name)).find_map(programs::old_pins).map(str::to_owned);
        let listed = list.map(|list| Package::listed(list, &name)).transpose()?.flatten().and_then(|package| package.pins);
        for pins in old.into_iter().chain(listed) {
            let package = package_of(&pins, backend)?;
            let updated = pinned_evr(&pins, backend, package).with_context(|| format!("the update of {name} pins no build"))?;
            let ours = ours.pins.as_deref().with_context(|| format!("this release has no {name}.pins"))?;
            let ours_package = package_of(ours, backend)?;
            let ours = pinned_evr(ours, backend, ours_package).with_context(|| format!("this release's {name}.pins pins no build"))?;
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
                .args(["-qp", "--nosignature", "--qf", "%{NAME}\t%{VERSION}-%{RELEASE}\t%{ARCH}\t%{LICENSE}"])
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
            format!("{}\t{full}\t{}\t{}", field("pkgname"), field("arch"), field("license"))
        }
    };
    let fields: Vec<&str> = header.split('\t').collect();
    ensure!(
        fields.len() == 4 && fields[0] == name && fields[1] == evr && fields[2] == "x86_64",
        "{} holds {header:?}, not {name} {evr}",
        file.display()
    );
    Ok(Build { package: name, license: fields[3].to_owned(), evr, url, sha256, file })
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
