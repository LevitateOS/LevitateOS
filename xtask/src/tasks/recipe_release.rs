//! `release recipe`: the standalone Recipe release (package name `recipe-pm`).
//!
//! Takes explicit inputs (the static `recipe`, the five Ginux tools, the runtime reference, the
//! recipes catalog), lets Recipe stage its own runtime tree, and packs that tree into every
//! release format. Nothing here needs rpmbuild, dpkg or abuild: RPM, deb and apk are written
//! in-process so the release builds on any host. The design is docs/recipe-standalone-release.md.
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

const PKG: &str = "recipe-pm";
const HOMEPAGE: &str = "https://github.com/LevitateOS/recipe";
const RELEASE_REPO: &str = "LevitateOS/recipe";
const PREBUILT_REPO: &str = "LevitateOS/prebuilt";
const MAINTAINER: &str = "LevitateOS <noreply@levitateos.org>";
/// Recipe's own licence; the package's tag is [`Notices::expression`]: this, Ginux's
/// Apache-2.0 and the SPDX union of the crates, Rust standard library and musl the
/// static programs link.
const OWN_LICENSE: &str = "MIT OR Apache-2.0";
const SUMMARY: &str = "Recipe, the package manager that builds software inside Ginux";
const DESCRIPTION: &str = "Recipe acquires, builds, installs, updates and removes software from \
recipes, running every build inside the Ginux sandbox. The package holds the static recipe \
command, Recipe's root-owned guard (the only program the sudoers rule names), the Ginux tools \
(CLI, privileged helper, image tool, runtime and allocator), a sudoers rule that lets the \
administrators' group run the guard, and the official recipe source. The runtime \
image (about 330 MB) is downloaded and imported on first use.";
const CONFFILES: [&str; 2] = ["etc/profile.d/recipe.sh", SUDOERS];
/// The sudoers rule `recipe runtime stage --sudoers GROUP` writes (mode 0440).
const SUDOERS: &str = "etc/sudoers.d/recipe-ginux";
/// Recipe's guard, built next to `recipe`; staged root-owned 0755 at `usr/libexec/recipe/recipe-ginux-guard`.
const GUARD_FILE: &str = "recipe-ginux-guard";
const MANIFEST: &str = "/usr/local/share/recipe/install-manifest";
/// The five Ginux files `--ginux-dir` holds, by these names.
const GINUX_FILES: [&str; 5] = ["ginux-cli", "ginux-helper", "ginux-image", "ginux-runtime", "libginux_allocator.so"];

const USAGE: &str = "usage: cargo xtask release recipe [--version V] [--out DIR] [--recipe-bin FILE] [--ginux-dir DIR] [--publish]

Builds the standalone Recipe release (package recipe-pm): tarball with install.sh, a
packager tarball, RPM, deb and apk, the AUR and Void build files, SHA256SUMS,
provenance.json and RELEASE_NOTES.md, into .artifacts/recipe-release/<version>/.

  --version V        release version (default: version in tools/recipe/Cargo.toml)
  --out DIR          output folder (default .artifacts/recipe-release/<version>; must be empty)
  --recipe-bin FILE  use this recipe instead of the static one from distro-builder (the published
                     prebuilt tools-<key16> of the current key when one exists, else compiled here)
                     (not static: the release is marked unofficial and cannot be published);
                     Recipe's guard, `recipe-ginux-guard`, is the file of that name next to it
  --ginux-dir DIR    use the Ginux files in DIR (ginux-cli, ginux-helper, ginux-image, ginux-runtime,
                     libginux_allocator.so) instead of building tools/ginux
  --publish          create the GitHub release in LevitateOS/recipe (official builds only)";

struct Args {
    version: Option<String>,
    out: Option<PathBuf>,
    recipe_bin: Option<PathBuf>,
    ginux_dir: Option<PathBuf>,
    publish: bool,
}

fn parse(args: &[String]) -> Result<Args> {
    let mut a = Args { version: None, out: None, recipe_bin: None, ginux_dir: None, publish: false };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next().cloned().with_context(|| format!("{name} needs a value\n\n{USAGE}"))
        };
        match arg.as_str() {
            "--version" => a.version = Some(value("--version")?),
            "--out" => a.out = Some(value("--out")?.into()),
            "--recipe-bin" => a.recipe_bin = Some(value("--recipe-bin")?.into()),
            "--ginux-dir" => a.ginux_dir = Some(value("--ginux-dir")?.into()),
            "--publish" => a.publish = true,
            other => bail!("unknown argument {other}\n\n{USAGE}"),
        }
    }
    Ok(a)
}

pub fn run(args: Vec<String>) -> Result<()> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let args = parse(&args)?;
    let _turn = crate::util::turn::take(&crate::util::turn::command_line())?;
    let root = crate::util::repo::repo_root()?;
    let recipe_dir = root.join("tools/recipe");
    let ginux_dir = root.join("tools/ginux");
    let catalog = root.join("recipes");

    let version = match args.version.clone() {
        Some(v) => v,
        None => cargo_version(&recipe_dir.join("Cargo.toml"))?,
    };
    ensure!(
        !version.is_empty() && version.chars().all(|c| c.is_ascii_digit() || c == '.'),
        "version {version:?} must be plain numbers and dots (the same string goes into RPM, deb, apk, AUR and Void); pass --version"
    );
    let out = args
        .out
        .clone()
        .unwrap_or_else(|| root.join(".artifacts/recipe-release").join(&version));
    if out.exists() && fs::read_dir(&out)?.next().is_some() {
        bail!("{} is not empty; remove it or pass --out DIR", out.display());
    }

    // Source identities.
    let sources = [
        ("tools/recipe", recipe_dir.clone()),
        ("tools/ginux", ginux_dir.clone()),
        ("recipes", catalog.clone()),
        ("superproject", root.clone()),
    ];
    let mut identities = serde_json::Map::new();
    let mut official = true;
    let mut dirty_names = vec![];
    for (name, dir) in &sources {
        let commit = git(dir, &["rev-parse", "HEAD"])?;
        // Submodule pointers are covered by their own entries.
        let dirty = !git(dir, &["status", "--porcelain", "--ignore-submodules=all"])?.is_empty();
        if dirty {
            official = false;
            dirty_names.push(*name);
        }
        println!("source   {name:<13} {commit}{}", if dirty { "  (dirty)" } else { "" });
        identities.insert((*name).into(), json!({ "commit": commit, "dirty": dirty }));
    }
    let recipe_commit = git(&recipe_dir, &["rev-parse", "HEAD"])?;
    let mtime: u64 = git(&recipe_dir, &["log", "-1", "--format=%ct"])?.parse()?;

    // Inputs.
    let mut inputs = serde_json::Map::new();
    let mut recipe_key = None;
    let mut recipe_source = None;
    let (recipe_bin, recipe_origin) = match &args.recipe_bin {
        Some(p) => (p.clone(), "--recipe-bin"),
        None => {
            let (key, dir, source) = build_recipe(&root)?;
            println!("input    recipe-key    {key}  ({source})");
            recipe_key = Some(key);
            recipe_source = Some(source);
            (dir.join("recipe"), "distro-builder prebuilt")
        }
    };
    ensure!(recipe_bin.is_file(), "recipe binary {} does not exist", recipe_bin.display());
    if !is_static_x86_64_elf(&recipe_bin)? {
        let msg = format!("{} is not a static x86_64 ELF (it would not run on any x86_64 Linux)", recipe_bin.display());
        if args.recipe_bin.is_none() {
            bail!("{msg}; `distro-builder prebuilt get tools levitate-recipe` should produce a static musl binary, check its output");
        }
        eprintln!("WARNING: {msg}. This release is marked \"official\": false and cannot be published.");
        official = false;
    }
    // Recipe's guard is built with recipe and lies next to it: the one program the sudoers
    // rule names, installed root-owned at /usr/libexec/recipe/recipe-ginux-guard.
    let guard = recipe_bin.with_file_name(GUARD_FILE);
    ensure!(
        guard.is_file(),
        "Recipe's guard {} does not exist; build it with recipe (cargo build --release --bin recipe-ginux-guard) and keep it next to the recipe binary",
        guard.display()
    );
    if !is_static_x86_64_elf(&guard)? {
        let msg = format!("the guard {} is not a static x86_64 ELF (it would not run on any x86_64 Linux)", guard.display());
        if args.recipe_bin.is_none() {
            bail!("{msg}; the distro-builder tools build of levitate-recipe should produce it static musl next to recipe, check its output");
        }
        eprintln!("WARNING: {msg}. This release is marked \"official\": false and cannot be published.");
        official = false;
    }
    let ginux = match &args.ginux_dir {
        Some(dir) => {
            let file = |name: &str| dir.join(name);
            Ginux {
                cli: file(GINUX_FILES[0]),
                helper: file(GINUX_FILES[1]),
                image: file(GINUX_FILES[2]),
                runtime: file(GINUX_FILES[3]),
                allocator: file(GINUX_FILES[4]),
            }
        }
        None => build_ginux(&root)?,
    };
    for (name, path) in ginux.files() {
        ensure!(path.is_file(), "Ginux file {name} ({}) does not exist", path.display());
    }
    // The runtime is freestanding; the CLI and image tool are static musl programs, so the
    // release runs on any x86_64 Linux.
    for (name, path) in [("runtime", &ginux.runtime), ("CLI", &ginux.cli), ("image tool", &ginux.image)] {
        if !is_static_x86_64_elf(path)? {
            let msg = format!("the Ginux {name} {} is not a static x86_64 ELF", path.display());
            if args.ginux_dir.is_none() {
                bail!("{msg}; distro-builder builds it static (recipe::ginux::tools), check its output");
            }
            eprintln!("WARNING: {msg}. This release is marked \"official\": false and cannot be published.");
            official = false;
        }
    }
    let (reference, image_digest) = runtime_reference(&recipe_dir)?;
    let short = &image_digest[..16];
    check_runtime_release(short)?;
    ensure!(catalog.join("index.json").is_file(), "recipes/ has no index.json; run `git submodule update --init recipes`");
    let index = catalog.join("index.json");
    let mut named: Vec<(&str, &Path)> = vec![("recipe", &recipe_bin), ("recipe guard", &guard)];
    named.extend(ginux.files());
    named.push(("catalog index", &index));
    for (name, path) in named {
        let hash = sha256_file(path)?;
        println!("input    {name:<13} {hash}  {}", path.display());
        inputs.insert(name.into(), json!({ "path": path.display().to_string(), "sha256": hash }));
    }
    println!("input    reference     {reference}");

    if args.publish {
        ensure!(
            official,
            "refusing --publish: this build is not official ({}). Build from clean sources with the static recipe from distro-builder and the Ginux tools built from tools/ginux",
            if dirty_names.is_empty() { "an input is not a static ELF".to_string() } else { format!("dirty: {}", dirty_names.join(", ")) }
        );
        check_publishable(&recipe_dir, &recipe_commit, &version)?;
    }

    // Third-party notices (REC-19): the crates, Rust standard library and musl that
    // recipe and its guard link (levitate-recipe's prepared source closure), and those of
    // the Ginux programs (tools/ginux's own workspace).
    let notices = Notices::compute(&root)?;
    println!("licence  {}", notices.expression);

    // Stage.
    fs::create_dir_all(&out)?;
    let out = out.canonicalize()?;
    let stage_usr = out.join("stage-usr");
    let stage_deb = out.join("stage-deb");
    let stage_local = out.join("stage-local");
    // The sudoers rule names the administrators' group: wheel everywhere but Debian and
    // Ubuntu, whose group is sudo (install.sh switches the tarball's rule where only sudo exists).
    for (dir, prefix, group) in [(&stage_usr, "/usr", "wheel"), (&stage_deb, "/usr", "sudo"), (&stage_local, "/usr/local", "wheel")] {
        stage(&recipe_bin, &guard, dir, prefix, group, &ginux, &reference, &catalog, &recipe_dir, &ginux_dir, &notices)?;
        println!("staged   {} (prefix {prefix}, sudoers group {group})", dir.display());
    }
    // Debian keeps a package's licence summary at /usr/share/doc/<package>/copyright.
    let copyright = stage_deb.join("usr/share/doc").join(PKG).join("copyright");
    fs::create_dir_all(copyright.parent().context("the copyright file has a folder")?)?;
    fs::write(&copyright, notices.dep5())?;
    let usr = collect(&stage_usr)?;
    let deb = collect(&stage_deb)?;
    let local = collect(&stage_local)?;

    // Assets.
    let v = &version;
    let sha_of = |name: &str| sha256_file(&out.join(name));
    let mut assets: Vec<String> = vec![];

    let tarball = format!("{PKG}-{v}-x86_64.tar.zst");
    let top = format!("{PKG}-{v}");
    let mut items = prefixed(&local, &format!("{top}/root/"));
    items.push(dir_item(&top, mtime));
    items.push(dir_item(&format!("{top}/root"), mtime));
    for (name, body, exec) in [
        ("install.sh", install_sh(), true),
        ("uninstall.sh", uninstall_sh(), true),
        ("README.txt", readme_txt(v, &notices.expression), false),
    ] {
        items.push(bytes_item(&format!("{top}/{name}"), body.into_bytes(), exec, mtime));
    }
    write_zst(&out.join(&tarball), &tar_bytes(&mut items, "", false, true, mtime)?)?;
    assets.push(tarball);

    let usr_tarball = format!("{PKG}-{v}-x86_64-usr.tar.zst");
    let mut items = usr.clone();
    write_zst(&out.join(&usr_tarball), &tar_bytes(&mut items, "", false, true, mtime)?)?;
    assets.push(usr_tarball.clone());

    let rpm_name = format!("{PKG}-{v}-1.x86_64.rpm");
    build_rpm(&usr, v, mtime, &out.join(&rpm_name), &notices.expression)?;
    assets.push(rpm_name);

    let deb_name = format!("{PKG}_{v}-1_amd64.deb");
    build_deb(&deb, v, mtime, &out.join(&deb_name))?;
    assets.push(deb_name);

    let apk_name = format!("{PKG}-{v}-r0.x86_64.apk");
    build_apk(&usr, v, mtime, &out.join(&apk_name), &notices.expression)?;
    assets.push(apk_name);

    let usr_sha = sha_of(&usr_tarball)?;
    let url = format!("{HOMEPAGE}/releases/download/{v}/{usr_tarball}");
    fs::create_dir_all(out.join("aur"))?;
    fs::write(out.join("aur/PKGBUILD"), pkgbuild(v, &usr_tarball, &url, &usr_sha, &notices.expression))?;
    fs::write(out.join("aur/.SRCINFO"), srcinfo(v, &usr_tarball, &url, &usr_sha, &notices.expression))?;
    fs::create_dir_all(out.join("void/srcpkgs/recipe-pm"))?;
    fs::write(out.join("void/srcpkgs/recipe-pm/template"), void_template(v, &url, &usr_sha, &notices.void_list()))?;

    let mut sums = String::new();
    let mut asset_info = serde_json::Map::new();
    let mut sorted = assets.clone();
    sorted.sort();
    for name in &sorted {
        let hash = sha_of(name)?;
        let size = fs::metadata(out.join(name))?.len();
        sums.push_str(&format!("{hash}  {name}\n"));
        asset_info.insert(name.clone(), json!({ "sha256": hash, "size": size }));
    }
    fs::write(out.join("SHA256SUMS"), &sums)?;

    let built = git(&root, &["show", "-s", "--format=%cI", "HEAD"]).ok();
    let build_time = Command::new("date").args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]).output()?;
    let provenance = json!({
        "package": PKG,
        "version": version,
        "official": official,
        "source_date_epoch": mtime,
        "sources": identities,
        "license": notices.expression,
        "runtime_reference": reference,
        "runtime_release": format!("recipe-runtime-{short}"),
        "recipe_origin": recipe_origin,
        "recipe_prebuilt_key": recipe_key,
        "recipe_prebuilt_source": recipe_source,
        "inputs": inputs,
        "assets": asset_info,
        "superproject_commit_time": built,
        "build_time": String::from_utf8_lossy(&build_time.stdout).trim(),
    });
    fs::write(out.join("provenance.json"), serde_json::to_string_pretty(&provenance)? + "\n")?;
    fs::write(out.join("RELEASE_NOTES.md"), release_notes(v, official))?;

    for name in &sorted {
        println!("asset    {:>10} B  {name}", fs::metadata(out.join(name))?.len());
    }
    println!("wrote    {}", out.display());
    if !official {
        println!("NOTE     this release is not official (dirty sources or a non-static input); --publish will refuse it");
    }

    if args.publish {
        publish(&out, v, &recipe_commit, &sorted)?;
    }
    println!(
        "\nNot published by this command:
  AUR:  copy {0}/aur/* into a clone of ssh://aur@aur.archlinux.org/recipe-pm.git, then `git add . && git commit && git push` (needs the GitHub release to exist first).
  Void: copy {0}/void/srcpkgs/recipe-pm into a void-packages checkout and open a pull request to void-linux/void-packages.",
        out.display()
    );
    Ok(())
}

// ---- inputs -------------------------------------------------------------------------------

fn cargo_version(manifest: &Path) -> Result<String> {
    let text = fs::read_to_string(manifest).with_context(|| format!("reading {}", manifest.display()))?;
    let mut in_package = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some(rest) = line.strip_prefix("version")
            && let Some(v) = rest.trim().strip_prefix('=')
        {
            return Ok(v.trim().trim_matches('"').to_string());
        }
    }
    bail!("no [package] version in {}; pass --version", manifest.display())
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().context("running git")?;
    ensure!(out.status.success(), "git -C {} {} failed: {}", dir.display(), args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut fs::File::open(path).with_context(|| format!("opening {}", path.display()))?, &mut hasher)?;
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// x86-64 ELF without a PT_INTERP program header (no dynamic loader, so it runs anywhere).
fn is_static_x86_64_elf(path: &Path) -> Result<bool> {
    let data = fs::read(path)?;
    ensure!(data.len() > 64 && data.starts_with(b"\x7fELF") && data[4] == 2 && data[5] == 1, "{} is not a 64-bit little-endian ELF file", path.display());
    let u16_at = |o: usize| u16::from_le_bytes([data[o], data[o + 1]]) as usize;
    let u64_at = |o: usize| u64::from_le_bytes(data[o..o + 8].try_into().unwrap()) as usize;
    ensure!(u16_at(0x12) == 0x3e, "{} is not an x86-64 ELF file", path.display());
    let (phoff, phentsize, phnum) = (u64_at(0x20), u16_at(0x36), u16_at(0x38));
    for i in 0..phnum {
        let at = phoff + i * phentsize;
        ensure!(at + 4 <= data.len(), "{} has a damaged program header table", path.display());
        if u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) == 3 {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The static Recipe through `distro-builder prebuilt get tools levitate-recipe`: the local
/// cache when it holds the current key, else the published release `tools-<key16>`, else
/// a compile. Returns the key, the cache directory and the builder's line saying which
/// (`from the local cache`, `downloaded tools-<key16>` or `compiled here`).
fn build_recipe(root: &Path) -> Result<(String, PathBuf, String)> {
    println!("getting the static recipe: distro-builder prebuilt get tools levitate-recipe");
    let command = distro_builder::cli::Command::PrebuiltGet { family: "tools".into(), name: "levitate-recipe".into(), distro: None };
    let text = crate::util::distro_builder::run_capture(root, &command)
        .context("getting the static recipe failed; fix that, or pass --recipe-bin FILE for an unofficial release")?;
    // `prebuilt get` ends with three lines: the key, the cache directory, the origin.
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    ensure!(lines.len() >= 3, "distro-builder prebuilt get printed no key, cache directory and origin (got: {text:?})");
    let n = lines.len();
    Ok((lines[n - 3].to_string(), PathBuf::from(lines[n - 2]), lines[n - 1].to_string()))
}

/// The five Ginux files the release ships.
struct Ginux {
    cli: PathBuf,
    helper: PathBuf,
    image: PathBuf,
    runtime: PathBuf,
    allocator: PathBuf,
}

impl Ginux {
    /// Each file with its name in `--ginux-dir`, in [`GINUX_FILES`] order.
    fn files(&self) -> [(&'static str, &Path); 5] {
        [
            (GINUX_FILES[0], &self.cli),
            (GINUX_FILES[1], &self.helper),
            (GINUX_FILES[2], &self.image),
            (GINUX_FILES[3], &self.runtime),
            (GINUX_FILES[4], &self.allocator),
        ]
    }
}

/// The Ginux tools built from tools/ginux exactly as OS builds build them
/// (`distro_builder::recipe::ginux::tools`).
fn build_ginux(root: &Path) -> Result<Ginux> {
    println!("building the Ginux tools from tools/ginux (distro-builder's recipe::ginux::tools)");
    let tools = distro_builder::recipe::ginux::tools(root)
        .context("building the Ginux tools failed; fix that, or pass --ginux-dir DIR for an unofficial release")?;
    Ok(Ginux {
        cli: tools.cli.clone(),
        helper: tools.helper.clone(),
        image: tools.image.clone(),
        runtime: tools.runtime.clone(),
        allocator: tools.allocator.clone(),
    })
}

/// The pinned compiler image: `local/recipe-compiler@sha256:<image_digest>` from
/// bootstrap/product-ci.json, and that manifest digest.
fn runtime_reference(recipe_dir: &Path) -> Result<(String, String)> {
    let path = recipe_dir.join("bootstrap/product-ci.json");
    let doc: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?)?;
    let digest = doc["image_digest"].as_str().with_context(|| format!("{} has no image_digest", path.display()))?;
    ensure!(digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit()), "image_digest in {} is not a sha256", path.display());
    Ok((format!("local/recipe-compiler@sha256:{digest}"), digest.to_string()))
}

fn gh(args: &[&str]) -> Result<std::process::Output> {
    Command::new("gh").args(args).output().context("running gh (install the GitHub CLI and run `gh auth login`)")
}

fn check_runtime_release(short: &str) -> Result<()> {
    let tag = format!("recipe-runtime-{short}");
    let out = gh(&["release", "view", &tag, "-R", PREBUILT_REPO, "--json", "assets"])?;
    ensure!(out.status.success(), "release {tag} does not exist in {PREBUILT_REPO}; `cargo xtask prebuilt publish-runtime` publishes it ({})", String::from_utf8_lossy(&out.stderr).trim());
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let has = doc["assets"].as_array().is_some_and(|a| a.iter().any(|x| x["name"] == "image.oci.tar.zst"));
    ensure!(has, "release {tag} in {PREBUILT_REPO} has no image.oci.tar.zst; `cargo xtask prebuilt publish-runtime` publishes it");
    println!("runtime  {tag} holds image.oci.tar.zst");
    Ok(())
}

fn check_publishable(recipe_dir: &Path, commit: &str, version: &str) -> Result<()> {
    let on_main = ["origin/master", "origin/main"].iter().any(|b| {
        Command::new("git")
            .arg("-C")
            .arg(recipe_dir)
            .args(["merge-base", "--is-ancestor", commit, b])
            .status()
            .is_ok_and(|s| s.success())
    });
    ensure!(on_main, "tools/recipe commit {commit} is not on origin/master; push tools/recipe first (`git -C tools/recipe push`), then rerun");
    let exists = gh(&["release", "view", version, "-R", RELEASE_REPO])?;
    ensure!(!exists.status.success(), "release {version} already exists in {RELEASE_REPO}; pick a new --version");
    Ok(())
}

// ---- staging ------------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn stage(recipe: &Path, guard: &Path, dir: &Path, prefix: &str, group: &str, ginux: &Ginux, reference: &str, catalog: &Path, recipe_dir: &Path, ginux_dir: &Path, notices: &Notices) -> Result<()> {
    fs::create_dir_all(dir)?;
    // No image layout: the runtime image is downloaded and imported on first use.
    let out = Command::new(recipe)
        .args(["runtime", "stage", "--root"])
        .arg(dir)
        .args(["--prefix", prefix])
        .arg("--ginux-cli")
        .arg(&ginux.cli)
        .arg("--ginux-helper")
        .arg(&ginux.helper)
        .arg("--ginux-image")
        .arg(&ginux.image)
        .arg("--ginux-runtime")
        .arg(&ginux.runtime)
        .arg("--ginux-allocator")
        .arg(&ginux.allocator)
        .arg("--recipe-guard")
        .arg(guard)
        .args(["--reference", reference, "--catalog"])
        .arg(catalog)
        .args(["--sudoers", group])
        .output()
        .with_context(|| format!("running {}", recipe.display()))?;
    ensure!(out.status.success(), "`recipe runtime stage` failed ({}): {}; the recipe must be the version that stages the public Ginux lifecycle (`runtime stage --ginux-cli ... --sudoers GROUP`)", out.status, String::from_utf8_lossy(&out.stderr).trim());

    let p = dir.join(prefix.trim_start_matches('/'));
    fs::create_dir_all(p.join("bin"))?;
    fs::copy(recipe, p.join("bin/recipe"))?;
    for (file, section) in [("recipe.1", "man1"), ("recipe-recipe.5", "man5"), ("recipe-helpers.7", "man7")] {
        copy_into(&recipe_dir.join("docs/man").join(file), &p.join("share/man").join(section).join(file))?;
    }
    for file in ["README.md", "WRITING_RECIPES.md", "docs/manual.md", "docs/helpers.md", "docs/recipe-format.md", "docs/runtime-limits.md", "docs/setup-linux.md"] {
        copy_into(&recipe_dir.join(file), &p.join("share/doc/recipe-pm").join(file))?;
    }
    for file in ["LICENSE-MIT", "LICENSE-APACHE"] {
        copy_into(&recipe_dir.join(file), &p.join("share/licenses/recipe-pm").join(file))?;
    }
    for file in ["LICENSE", "NOTICE"] {
        copy_into(&ginux_dir.join(file), &p.join("share/licenses/recipe-pm/ginux").join(file))?;
    }
    for (folder, text) in [("share/licenses/recipe-pm", &notices.recipe_text), ("share/licenses/recipe-pm/ginux", &notices.ginux_text)] {
        fs::write(p.join(folder).join(distro_builder::notices::NOTICE_FILE), text)?;
    }
    Ok(())
}

/// The third-party notices of the release and the licence they add up to.
struct Notices {
    /// `THIRD-PARTY-LICENSES.txt` of recipe and its guard.
    recipe_text: String,
    /// `THIRD-PARTY-LICENSES.txt` of the Ginux programs.
    ginux_text: String,
    /// The SPDX union of what recipe links.
    recipe_union: String,
    /// The SPDX union of what the Ginux programs link.
    ginux_union: String,
    /// The package's licence tag: `(MIT OR Apache-2.0) AND Apache-2.0 AND <union>`.
    expression: String,
}

impl Notices {
    fn compute(root: &Path) -> Result<Self> {
        let recipe = distro_builder::recipe::tools::tool_notice(root, &["levitate-recipe"], "recipe-pm")
            .context("writing recipe's third-party notice")?;
        let ginux = distro_builder::notices::ginux(root).context("writing Ginux's third-party notice")?;
        let mut both = recipe.clone();
        both.merge(ginux.clone());
        Ok(Self {
            recipe_text: recipe.render(),
            ginux_text: ginux.render(),
            recipe_union: recipe.spdx_union(),
            ginux_union: ginux.spdx_union(),
            expression: format!("({OWN_LICENSE}) AND Apache-2.0 AND {}", both.spdx_union()),
        })
    }

    /// Void's `license` field: the licence ids, comma-separated (its template takes a list,
    /// not an expression).
    fn void_list(&self) -> String {
        let ids: std::collections::BTreeSet<String> = distro_builder::notices::licence_ids(&self.expression).into_iter().collect();
        ids.into_iter().collect::<Vec<_>>().join(", ")
    }

    /// `usr/share/doc/recipe-pm/copyright` in Debian's machine-readable format (DEP-5):
    /// one paragraph per component, pointing at its licence folder.
    fn dep5(&self) -> String {
        let debian = |expression: &str| expression.replace(" AND ", " and ").replace(" OR ", " or ").replace(" WITH ", " with ");
        format!(
            "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: {PKG}
Upstream-Contact: {MAINTAINER}
Source: {HOMEPAGE}

Files: *
Copyright: LevitateOS Contributors
License: ({own}) and {recipe}
 Recipe (/usr/bin/recipe, /usr/libexec/recipe/recipe-ginux-guard, the official recipe source
 and the documentation) is under MIT or Apache-2.0: /usr/share/licenses/{PKG}/LICENSE-MIT and
 /usr/share/licenses/{PKG}/LICENSE-APACHE. The crates, Rust standard library and musl linked
 into recipe and its guard, with their licence texts:
 /usr/share/licenses/{PKG}/THIRD-PARTY-LICENSES.txt.

Files: usr/libexec/recipe/ginux usr/libexec/ginux/* usr/lib64/ginux/*
Copyright: The Ginux authors (see NOTICE)
License: Apache-2.0 and {ginux}
 Ginux is under Apache-2.0: /usr/share/licenses/{PKG}/ginux/LICENSE and
 /usr/share/licenses/{PKG}/ginux/NOTICE. The crates, Rust standard library and musl linked into
 the Ginux programs, with their licence texts:
 /usr/share/licenses/{PKG}/ginux/THIRD-PARTY-LICENSES.txt.
",
            own = debian(OWN_LICENSE),
            recipe = debian(&self.recipe_union),
            ginux = debian(&self.ginux_union),
        )
    }
}

fn copy_into(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to.parent().unwrap())?;
    fs::copy(from, to).with_context(|| format!("copying {} (is the submodule checked out?)", from.display()))?;
    Ok(())
}

// ---- tree and archive plumbing --------------------------------------------------------------

#[derive(Clone)]
enum Kind {
    Dir,
    File(Vec<u8>),
    Link(String),
}

/// One archive entry. Owners are always root; modes are normalised (dirs 0755, files 0644,
/// executables 0755, the sudoers rule 0440); `mtime` is the source commit time.
#[derive(Clone)]
struct Item {
    path: String,
    kind: Kind,
    mode: u32,
    mtime: u64,
}

fn dir_item(path: &str, mtime: u64) -> Item {
    Item { path: path.into(), kind: Kind::Dir, mode: 0o755, mtime }
}

fn bytes_item(path: &str, data: Vec<u8>, exec: bool, mtime: u64) -> Item {
    Item { path: path.into(), kind: Kind::File(data), mode: if exec { 0o755 } else { 0o644 }, mtime }
}

/// Every entry under `dir`, sorted by path (mtime 0 means "the source commit time", set by `tar_bytes`).
fn collect(dir: &Path) -> Result<Vec<Item>> {
    fn walk(base: &Path, rel: &Path, out: &mut Vec<Item>) -> Result<()> {
        let mut names: Vec<_> = fs::read_dir(base.join(rel))?.collect::<std::io::Result<Vec<_>>>()?;
        names.sort_by_key(|e| e.file_name());
        for entry in names {
            let rel = rel.join(entry.file_name());
            let meta = fs::symlink_metadata(entry.path())?;
            let path = rel.to_string_lossy().to_string();
            if meta.is_dir() {
                out.push(Item { path, kind: Kind::Dir, mode: 0o755, mtime: 0 });
                walk(base, &rel, out)?;
            } else if meta.is_symlink() {
                let target = fs::read_link(entry.path())?.to_string_lossy().to_string();
                out.push(Item { path, kind: Kind::Link(target), mode: 0o777, mtime: 0 });
            } else {
                use std::os::unix::fs::PermissionsExt;
                let exec = meta.permissions().mode() & 0o111 != 0;
                // sudo ignores a rule file others could change; 0440 is its own mode.
                let mode = if path == SUDOERS { 0o440 } else if exec { 0o755 } else { 0o644 };
                out.push(Item { path, kind: Kind::File(fs::read(entry.path())?), mode, mtime: 0 });
            }
        }
        Ok(())
    }
    let mut items = vec![];
    walk(dir, Path::new(""), &mut items)?;
    Ok(items)
}

fn prefixed(items: &[Item], prefix: &str) -> Vec<Item> {
    items.iter().map(|i| Item { path: format!("{prefix}{}", i.path), ..i.clone() }).collect()
}

/// A tar of `items` (sorted by path). `prefix` goes before each path ("./" for deb);
/// `sha1_pax` adds abuild's `APK-TOOLS.checksum.SHA1` header; `end` keeps the two zero
/// end-of-archive blocks (abuild cuts them from the apk control tar).
fn tar_bytes(items: &mut [Item], prefix: &str, sha1_pax: bool, end: bool, mtime: u64) -> Result<Vec<u8>> {
    use sha1::Digest as _;
    items.sort_by(|a, b| a.path.cmp(&b.path));
    let mut builder = tar::Builder::new(Vec::new());
    for item in items.iter() {
        let mut name = format!("{prefix}{}", item.path);
        let mut header = tar::Header::new_gnu();
        header.set_uid(0);
        header.set_gid(0);
        header.set_username("root")?;
        header.set_groupname("root")?;
        header.set_mtime(if item.mtime == 0 { mtime } else { item.mtime });
        header.set_mode(item.mode);
        match &item.kind {
            Kind::Dir => {
                if !name.ends_with('/') {
                    name.push('/');
                }
                header.set_entry_type(tar::EntryType::Directory);
                header.set_size(0);
                append(&mut builder, &mut header, &name, None, std::io::empty())?;
            }
            Kind::File(data) => {
                if sha1_pax {
                    let digest = sha1::Sha1::digest(data);
                    builder.append_pax_extensions([("APK-TOOLS.checksum.SHA1", hex(&digest).as_bytes())])?;
                }
                header.set_entry_type(tar::EntryType::Regular);
                header.set_size(data.len() as u64);
                append(&mut builder, &mut header, &name, None, &data[..])?;
            }
            Kind::Link(target) => {
                if sha1_pax {
                    let digest = sha1::Sha1::digest(target.as_bytes());
                    builder.append_pax_extensions([("APK-TOOLS.checksum.SHA1", hex(&digest).as_bytes())])?;
                }
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_size(0);
                append(&mut builder, &mut header, &name, Some(target), std::io::empty())?;
            }
        }
    }
    let mut bytes = builder.into_inner()?;
    if !end {
        ensure!(bytes.len() >= 1024 && bytes[bytes.len() - 1024..].iter().all(|b| *b == 0), "tar writer did not end with two zero blocks");
        bytes.truncate(bytes.len() - 1024);
    }
    Ok(bytes)
}

/// Appends one entry under exactly `name`. The tar crate's path setter drops a leading "./",
/// but deb archives are conventionally `./usr/...`, so short names are written verbatim;
/// long ones fall back to the crate's GNU long-name extension.
fn append(builder: &mut tar::Builder<Vec<u8>>, header: &mut tar::Header, name: &str, link: Option<&str>, data: impl std::io::Read) -> Result<()> {
    if name.len() < 100 && link.is_none_or(|l| l.len() < 100) {
        let old = header.as_old_mut();
        old.name = [0; 100];
        old.name[..name.len()].copy_from_slice(name.as_bytes());
        if let Some(target) = link {
            header.set_link_name(target)?;
        }
        header.set_cksum();
        builder.append(header, data)?;
    } else if let Some(target) = link {
        builder.append_link(header, name, target)?;
    } else {
        builder.append_data(header, name, data)?;
    }
    Ok(())
}

fn write_zst(path: &Path, tar: &[u8]) -> Result<()> {
    fs::write(path, zstd::stream::encode_all(tar, 19)?)?;
    Ok(())
}

fn gzip(data: &[u8]) -> Result<Vec<u8>> {
    let mut enc = flate2::GzBuilder::new().mtime(0).write(Vec::new(), flate2::Compression::best());
    enc.write_all(data)?;
    Ok(enc.finish()?)
}

fn xz(data: &[u8]) -> Result<Vec<u8>> {
    let mut enc = xz2::write::XzEncoder::new(Vec::new(), 6);
    enc.write_all(data)?;
    Ok(enc.finish()?)
}

/// The directories the package owns: Recipe's own and Ginux's (`usr/libexec/ginux`, `usr/lib64/ginux`).
fn is_recipe_dir(path: &str) -> bool {
    path.split('/').any(|c| c.starts_with("recipe") || c == "ginux")
}

// ---- RPM ----------------------------------------------------------------------------------

fn build_rpm(usr: &[Item], v: &str, mtime: u64, out: &Path, license: &str) -> Result<()> {
    let mut b = rpm::PackageBuilder::new(PKG, v, license, "x86_64", SUMMARY);
    b.using_config(rpm::BuildConfig::v4().source_date(u32::try_from(mtime)?).compression(rpm::CompressionType::Gzip))
        .release("1")
        .url(HOMEPAGE)
        .description(DESCRIPTION)
        .packager(MAINTAINER)
        .vendor("LevitateOS");
    let mut items = usr.to_vec();
    items.sort_by(|a, b| a.path.cmp(&b.path));
    for item in &items {
        let dest = format!("/{}", item.path);
        match &item.kind {
            Kind::Dir if is_recipe_dir(&item.path) => {
                b.with_dir_entry(rpm::FileOptions::dir(dest).permissions(0o755).user("root").group("root"))?;
            }
            Kind::Dir => {}
            Kind::File(data) => {
                let mut o = rpm::FileOptions::new(dest).permissions(item.mode as u16).user("root").group("root");
                if CONFFILES.contains(&item.path.as_str()) {
                    o = o.config().noreplace();
                } else if item.path.contains("/share/doc/") || item.path.contains("/share/man/") {
                    o = o.doc();
                }
                b.with_file_contents(data.clone(), o)?;
            }
            Kind::Link(target) => {
                b.with_symlink(rpm::FileOptions::symlink(dest, target.clone()))?;
            }
        }
    }
    b.build()?.write_file(out)?;
    Ok(())
}

// ---- deb ----------------------------------------------------------------------------------

fn build_deb(usr: &[Item], v: &str, mtime: u64, out: &Path) -> Result<()> {
    use md5::Digest as _;
    let mut data_items = usr.to_vec();
    data_items.push(dir_item("", mtime));
    let installed_kib: usize = usr.iter().map(|i| if let Kind::File(d) = &i.kind { d.len() } else { 0 }).sum::<usize>().div_ceil(1024);
    let mut md5sums = String::new();
    let mut files = usr.to_vec();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    for i in &files {
        if let Kind::File(d) = &i.kind {
            md5sums.push_str(&format!("{}  {}\n", hex(&md5::Md5::digest(d)), i.path));
        }
    }
    let long: String = DESCRIPTION.split(". ").collect::<Vec<_>>().join(".\n").lines().map(|l| format!(" {l}\n")).collect();
    let control = format!(
        "Package: {PKG}\nVersion: {v}-1\nArchitecture: amd64\nMaintainer: {MAINTAINER}\nInstalled-Size: {installed_kib}\nSection: admin\nPriority: optional\nHomepage: {HOMEPAGE}\nDescription: {SUMMARY}\n{long}"
    );
    let conffiles: String = CONFFILES.iter().map(|c| format!("/{c}\n")).collect();
    let mut control_items = vec![
        dir_item("", mtime),
        bytes_item("control", control.into_bytes(), false, mtime),
        bytes_item("md5sums", md5sums.into_bytes(), false, mtime),
        bytes_item("conffiles", conffiles.into_bytes(), false, mtime),
    ];
    let control_tar = xz(&tar_bytes(&mut control_items, "./", false, true, mtime)?)?;
    let data_tar = xz(&tar_bytes(&mut data_items, "./", false, true, mtime)?)?;
    let mut ar = b"!<arch>\n".to_vec();
    for (name, body) in [("debian-binary", &b"2.0\n"[..]), ("control.tar.xz", &control_tar), ("data.tar.xz", &data_tar)] {
        ar.extend(format!("{name:<16}{mtime:<12}{:<6}{:<6}{:<8}{:<10}`\n", 0, 0, "100644", body.len()).as_bytes());
        ar.extend(body);
        if body.len() % 2 == 1 {
            ar.push(b'\n');
        }
    }
    fs::write(out, ar)?;
    Ok(())
}

// ---- apk ----------------------------------------------------------------------------------

fn build_apk(usr: &[Item], v: &str, mtime: u64, out: &Path, license: &str) -> Result<()> {
    let mut data_items = usr.to_vec();
    let size: usize = usr.iter().map(|i| if let Kind::File(d) = &i.kind { d.len() } else { 0 }).sum();
    let data_gz = gzip(&tar_bytes(&mut data_items, "", true, true, mtime)?)?;
    let datahash = hex(&Sha256::digest(&data_gz));
    let pkginfo = format!(
        "# Generated by cargo xtask release recipe\npkgname = {PKG}\npkgver = {v}-r0\npkgdesc = {SUMMARY}\nurl = {HOMEPAGE}\nbuilddate = {mtime}\npackager = {MAINTAINER}\nsize = {size}\narch = x86_64\norigin = {PKG}\nlicense = {license}\ndatahash = {datahash}\n"
    );
    let mut control_items = vec![bytes_item(".PKGINFO", pkginfo.into_bytes(), false, mtime)];
    // Sorted order puts .PKGINFO first; abuild cuts the end-of-archive blocks of this tar only.
    let control_tar = tar_bytes(&mut control_items, "", false, false, mtime)?;
    let mut apk = gzip(&control_tar)?;
    apk.extend(&data_gz);
    fs::write(out, apk)?;
    Ok(())
}

// ---- scripts and build files ------------------------------------------------------------------

fn fill(template: &str, pairs: &[(&str, &str)]) -> String {
    pairs.iter().fold(template.to_string(), |text, (key, value)| text.replace(key, value))
}

fn install_sh() -> String {
    fill(
        r##"#!/bin/sh
# Installs recipe-pm from this folder's root/ into ${DESTDIR:-/}.
# Ordinary users cannot write to /usr/local: run it as root (sudo sh install.sh).
# Set DESTDIR=DIR to install into a staging folder instead (no root needed).
set -eu

here=$(cd "$(dirname "$0")" && pwd)
dest=${DESTDIR:-}
dest=${dest%/}
if [ -z "$dest" ] && [ "$(id -u)" != 0 ]; then
    echo "install.sh: installing into / needs root. Run: sudo sh $0" >&2
    echo "            or set DESTDIR=DIR to install into a folder." >&2
    exit 1
fi
if [ ! -d "$here/root" ]; then
    echo "install.sh: $here/root is missing; run this script from the unpacked recipe-pm folder." >&2
    exit 1
fi
if [ -n "$dest" ]; then
    mkdir -p "$dest"
    dest=$(cd "$dest" && pwd)
fi

manifest=@MANIFEST@
list=$(mktemp)
dirs=$(mktemp)
files=$(mktemp)
trap 'rm -f "$list" "$dirs" "$files"' EXIT
cd "$here/root"

# Directories that do not exist yet are created 0755; existing ones are left as they are.
find . -mindepth 1 -type d | LC_ALL=C sort > "$dirs"
while IFS= read -r d; do
    p=${d#.}
    if [ ! -d "$dest$p" ]; then
        mkdir "$dest$p"
        chmod 0755 "$dest$p"
        printf 'd %s\n' "$p"
    fi
done < "$dirs" > "$list"

find . \( -type f -o -type l \) | LC_ALL=C sort > "$files"
while IFS= read -r f; do
    p=${f#.}
    if [ -L "$f" ]; then
        rm -f "$dest$p"
        cp -P "$f" "$dest$p"
    elif [ "$p" = /@SUDOERS@ ]; then
        install -m 0440 "$f" "$dest$p"
    elif [ -x "$f" ]; then
        install -m 0755 "$f" "$dest$p"
    else
        install -m 0644 "$f" "$dest$p"
    fi
    printf 'f %s\n' "$p"
done < "$files" >> "$list"

# Keep the directories an earlier install created, so uninstall.sh can remove them.
if [ -f "$dest$manifest" ]; then
    grep '^d ' "$dest$manifest" >> "$list" || true
fi
printf 'f %s\n' "$manifest" >> "$list"
LC_ALL=C sort -u "$list" > "$dest$manifest"
echo "installed $(grep -c '^f ' "$dest$manifest") files; manifest: $dest$manifest"

# The sudoers rule names the administrators' group wheel; where only sudo exists
# (Debian, Ubuntu) the rule names sudo instead. A file name with a dot is one sudo skips.
rule=$dest/@SUDOERS@
group=wheel
if ! getent group wheel >/dev/null 2>&1 && getent group sudo >/dev/null 2>&1; then
    group=sudo
    sed 's/wheel/sudo/g' "$rule" > "$rule.new"
    chmod 0440 "$rule.new"
    mv -f "$rule.new" "$rule"
fi

cat <<EOF

Recipe is installed. To use it in this shell now:
    . /etc/profile.d/recipe.sh
or open a new login shell. Then try: recipe list

Recipe builds inside Ginux, whose helper runs as root: root and the members of
the group $group (the sudoers rule /@SUDOERS@) can use it. Recipes that start no
program also run for everyone else.

The first recipe run downloads the runtime image (about 330 MB) into
\$XDG_CACHE_HOME/recipe/images (default ~/.cache/recipe/images; root: /root/.cache/recipe)
and imports it into Ginux under /var/lib/recipe/ginux.
EOF
"##,
        &[("@MANIFEST@", MANIFEST), ("@SUDOERS@", SUDOERS)],
    )
}

fn uninstall_sh() -> String {
    fill(
        r##"#!/bin/sh
# Removes what install.sh installed, as listed in its manifest.
# Set DESTDIR=DIR if you installed into a folder.
set -eu

dest=${DESTDIR:-}
dest=${dest%/}
if [ -z "$dest" ] && [ "$(id -u)" != 0 ]; then
    echo "uninstall.sh: removing from / needs root. Run: sudo sh $0" >&2
    exit 1
fi
[ -z "$dest" ] || dest=$(cd "$dest" && pwd)
manifest=@MANIFEST@
if [ ! -f "$dest$manifest" ]; then
    echo "uninstall.sh: $dest$manifest is missing; recipe-pm was not installed by install.sh here." >&2
    exit 1
fi

list=$(mktemp)
trap 'rm -f "$list"' EXIT
cp "$dest$manifest" "$list"
while IFS= read -r line; do
    case $line in
        "f "*) rm -f "$dest${line#f }" ;;
    esac
done < "$list"
# Only folders install.sh created, and only when they are empty now (deepest first).
LC_ALL=C sort -r "$list" > "$list.rev"
while IFS= read -r line; do
    case $line in
        "d "*) rmdir "$dest${line#d }" 2>/dev/null || true ;;
    esac
done < "$list.rev"
rm -f "$list.rev"

cat <<'EOF'
recipe-pm is removed. Left in place on purpose:
    software installed with recipe: /var/lib/recipe (for everyone) and ~/.local/share/recipe (per user)
    downloaded runtime images:      ~/.cache/recipe (root: /root/.cache/recipe)
    images imported into Ginux:     /var/lib/recipe/ginux and /run/recipe/ginux (root-owned)
Delete those folders yourself if you want them gone.
EOF
"##,
        &[("@MANIFEST@", MANIFEST)],
    )
}

fn readme_txt(v: &str, license: &str) -> String {
    format!(
        "recipe-pm {v}

Recipe, the package manager that builds software inside Ginux, for any x86_64 Linux.

Install (as root):
    sudo sh install.sh
It copies root/ into /usr/local (and /etc/profile.d/recipe.sh), writes the list of
installed files to {MANIFEST}. Recipe's guard goes to /usr/libexec/recipe, Ginux's root-run
tools to /usr/libexec/ginux and /usr/lib64/ginux, and the sudoers rule /{SUDOERS} lets the
group wheel (sudo on Debian and Ubuntu, picked by install.sh) run the guard (which allows
only Recipe's instance verbs on recipe-<uid>-* instances, then runs Ginux's helper) on
Recipe's own roots.
Remove it with: sudo sh uninstall.sh

The first recipe run downloads the runtime image (about 330 MB) to
$XDG_CACHE_HOME/recipe/images and imports it into Ginux (/var/lib/recipe/ginux).
Nothing else is fetched at install time.

Root installs software for everyone; the members of the administrators' group install
it for themselves too. Every build that starts a program runs in Ginux through its
root helper, which other users cannot run; recipes that start no program run for anyone.

Homepage: {HOMEPAGE}
License: {license}
Recipe is MIT OR Apache-2.0 and Ginux Apache-2.0; the rest are the crates, Rust standard library and
musl linked into the static programs. The texts are in root/usr/local/share/licenses/recipe-pm
(THIRD-PARTY-LICENSES.txt lists what recipe links) and its ginux folder (Ginux's LICENSE, NOTICE and
THIRD-PARTY-LICENSES.txt).
"
    )
}

fn pkgbuild(v: &str, file: &str, url: &str, sha: &str, license: &str) -> String {
    fill(
        r##"# Maintainer: @MAINTAINER@
pkgname=recipe-pm
pkgver=@V@
pkgrel=1
pkgdesc='@SUMMARY@'
arch=('x86_64')
url='@HOMEPAGE@'
license=('@LICENSE@')
backup=('etc/profile.d/recipe.sh' 'etc/sudoers.d/recipe-ginux')
options=(!strip !debug)
source=('@FILE@::@URL@')
sha256sums=('@SHA@')

package() {
    cd "$srcdir"
    cp -a usr etc "$pkgdir/"
}
"##,
        &[("@MAINTAINER@", MAINTAINER), ("@V@", v), ("@SUMMARY@", SUMMARY), ("@HOMEPAGE@", HOMEPAGE), ("@FILE@", file), ("@URL@", url), ("@SHA@", sha), ("@LICENSE@", license)],
    )
}

/// The text `makepkg --printsrcinfo` prints for `pkgbuild`.
fn srcinfo(v: &str, file: &str, url: &str, sha: &str, license: &str) -> String {
    fill(
        "pkgbase = recipe-pm
\tpkgdesc = @SUMMARY@
\tpkgver = @V@
\tpkgrel = 1
\turl = @HOMEPAGE@
\tarch = x86_64
\tlicense = @LICENSE@
\toptions = !strip
\toptions = !debug
\tbackup = etc/profile.d/recipe.sh
\tbackup = etc/sudoers.d/recipe-ginux
\tsource = @FILE@::@URL@
\tsha256sums = @SHA@

pkgname = recipe-pm
",
        &[("@SUMMARY@", SUMMARY), ("@V@", v), ("@HOMEPAGE@", HOMEPAGE), ("@FILE@", file), ("@URL@", url), ("@SHA@", sha), ("@LICENSE@", license)],
    )
}

fn void_template(v: &str, url: &str, sha: &str, license: &str) -> String {
    fill(
        r##"# Template file for 'recipe-pm'
pkgname=recipe-pm
version=@V@
revision=1
archs="x86_64 x86_64-musl"
create_wrksrc=yes
short_desc="@SUMMARY@"
maintainer="@MAINTAINER@"
license="@LICENSE@"
homepage="@HOMEPAGE@"
distfiles="@URL@"
checksum=@SHA@
nostrip=yes
conf_files="/etc/profile.d/recipe.sh /etc/sudoers.d/recipe-ginux"

do_install() {
	vmkdir usr
	vmkdir etc
	cp -a usr/. ${DESTDIR}/usr/
	cp -a etc/. ${DESTDIR}/etc/
}
"##,
        &[("@V@", v), ("@SUMMARY@", SUMMARY), ("@MAINTAINER@", MAINTAINER), ("@HOMEPAGE@", HOMEPAGE), ("@URL@", url), ("@SHA@", sha), ("@LICENSE@", license)],
    )
}

fn release_notes(v: &str, official: bool) -> String {
    let unofficial = if official {
        ""
    } else {
        "\n> This build is NOT official (dirty sources or a non-static input). Do not publish it.\n"
    };
    fill(
        r##"# recipe-pm @V@
@UNOFFICIAL@
Recipe is the package manager that builds software inside Ginux, for any x86_64 Linux.
The package holds the static `recipe` command, Recipe's guard, the Ginux tools (the `ginux` CLI,
the privileged helper, image tool, runtime and allocator), a sudoers rule for the administrators'
group, the official recipe source and the manual pages. The command stays `recipe`; the
package is `recipe-pm`.

The runtime image (about 330 MB) is downloaded on the first recipe run into
`$XDG_CACHE_HOME/recipe/images` (default `~/.cache/recipe/images`) and imported into Ginux
under `/var/lib/recipe/ginux`. No package contains it. Root installs software for everyone
(in `/var/lib/recipe`); administrators also for themselves (in `~/.local/share/recipe`).

## Install

| Format | Command |
|---|---|
| Tarball | `tar --zstd -xf recipe-pm-@V@-x86_64.tar.zst && cd recipe-pm-@V@ && sudo sh install.sh` (installs to `/usr/local`; `sudo sh uninstall.sh` removes it) |
| RPM (Fedora, RHEL family, openSUSE) | `sudo rpm -i recipe-pm-@V@-1.x86_64.rpm` (or `dnf install ./recipe-pm-@V@-1.x86_64.rpm`) |
| deb (Debian, Ubuntu) | `sudo apt install ./recipe-pm_@V@-1_amd64.deb` |
| apk (Alpine) | `sudo apk add --allow-untrusted recipe-pm-@V@-r0.x86_64.apk` (unsigned until package signing exists) |
| AUR (Arch) | the `recipe-pm` package (`PKGBUILD` and `.SRCINFO` built from this release's `-usr` tarball) |
| Void | the `recipe-pm` xbps-src template (built from this release's `-usr` tarball) |
| Packagers | `recipe-pm-@V@-x86_64-usr.tar.zst` holds `usr/` and `etc/` as installed to `/usr` |

Then open a new login shell (or `. /etc/profile.d/recipe.sh`) and run `recipe list`.

## Who can run Ginux

Every build that starts a program runs in a Ginux instance, created and started by Ginux's
helper as root. `sudo` runs only Recipe's guard, `/usr/libexec/recipe/recipe-ginux-guard`:
`/etc/sudoers.d/recipe-ginux` lets the administrators' group run it on Recipe's own roots
without a password (`wheel` in the RPM, apk, AUR and Void packages, `sudo` in the deb, and
whichever of the two exists for `install.sh`). The guard allows only Recipe's instance verbs
on instances named `recipe-<uid>-*`, re-renders the instance config, accepts for non-root callers only
images listed in the root-owned `/usr/libexec/recipe/runtime-images` (no `import-image`: the installer
imports the image as root) and clears the environment, then runs the helper: a passwordless sandbox
for group members from trusted images. Give the rule only to people you would also trust with root
(see Recipe's `docs/runtime-limits.md`, "Privileges").
Other users run only recipes that start no program; root needs no rule. The package installs
the guard at `/usr/libexec/recipe` and Ginux's root-run tools at `/usr/libexec/ginux` and
`/usr/lib64/ginux` whatever its prefix.

## Files

`SHA256SUMS` lists every asset; `provenance.json` records the source commits, the runtime
reference and the sha256 of every input.
"##,
        &[("@V@", v), ("@UNOFFICIAL@", unofficial)],
    )
}

// ---- publish --------------------------------------------------------------------------------

fn publish(out: &Path, v: &str, commit: &str, assets: &[String]) -> Result<()> {
    println!("publishing release {v} to {RELEASE_REPO}");
    let title = format!("{PKG} {v}");
    let notes = out.join("RELEASE_NOTES.md");
    let mut create = Command::new("gh");
    create
        .args(["release", "create", v, "-R", RELEASE_REPO, "--target", commit, "--title", &title, "--notes-file"])
        .arg(&notes);
    for name in assets.iter().map(String::as_str).chain(["SHA256SUMS", "provenance.json"]) {
        create.arg(out.join(name));
    }
    let status = create.status().context("running gh")?;
    ensure!(status.success(), "gh release create failed ({status}); if the release was created partly, delete it with `gh release delete {v} -R {RELEASE_REPO}` and rerun");
    println!("published https://github.com/{RELEASE_REPO}/releases/tag/{v}");
    Ok(())
}
