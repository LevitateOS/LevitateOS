//! What `cargo xtask build` does before an image is built (hard rule, the owner, 2026-12-29):
//! everything in it and in the recipes is made the newest, by itself, and then the image is built
//! on the build machine.
//!
//! On the development computer, in this order: what only a person can fix refuses
//! ([`fresh::person_problems`]); package locks, the recipes' packages and the programs the recipes
//! pin move and are pushed; prebuilts of ours with a new key are compiled on the build machine,
//! published from here and pinned; the build machine takes that commit and builds the image.
//! What cannot be made the newest stops the build and is named.
//!
//! `recipes/index.json` is never written here. Installed systems read the recipes at the commit it
//! names, so the pins of the next image do not reach them before that release is published
//! (docs/release-runbook.md, sections 3 and 10).
//!
//! On the build machine (known by its host name), and for the builds of a gate run, nothing is moved: `fresh` refuses what
//! is not current. The build machine has no login to push or publish with.

use anyhow::{Context, Result, bail, ensure};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::check::StalePart;
use super::fresh::{self, git};
use super::latest::{self, Problem};
use super::{base, check, groups, recipe_pins};
use crate::cli::Distro;
use crate::util::exit;

/// The host name the build machine's setup gives it (`setup/user-data` in LevitateOS/build-machine).
const MACHINE: &str = "levitate-build";
/// The checkout of LevitateOS/build-machine, whose scripts reach the machine.
const SCRIPTS: &str = ".artifacts/infra-build";
const PREBUILTS_JOB: &str = "prebuilts";

pub struct Image<'a> {
    pub distros: Vec<Distro>,
    pub without: &'a [(String, String)],
    /// It has a kernel, which must be there.
    pub kernel: bool,
    pub here: bool,
    pub plan: bool,
}

pub fn on_build_machine() -> bool {
    std::fs::read_to_string("/proc/sys/kernel/hostname").is_ok_and(|name| name.trim() == MACHINE)
}

/// Builds where it was started, and moves nothing.
fn stays() -> bool {
    fresh::in_gate() || on_build_machine()
}

/// Whether this computer does the building, and so waits for its turn.
pub fn builds_here(here: bool, plan: bool) -> bool {
    !plan && (here || stays())
}

/// Everything before the image build. True when the caller builds the image now, on this computer.
pub fn prepare(root: &Path, image: &Image) -> Result<bool> {
    let ids: Vec<String> = image.distros.iter().map(|d| d.id().to_string()).collect();
    if stays() && !image.plan {
        fresh::require_current(root, &ids, image.without, fresh::in_gate())?;
        return Ok(true);
    }
    let mut problems = fresh::person_problems(root, &ids, image.without);
    // The build machine has its own kernels; they are asked for below, once it runs.
    if image.kernel && image.here {
        for distro in &image.distros {
            if let Err(reason) = super::kernels::status(distro)? {
                problems.push(format!("the {} kernel is {reason}; {}", distro.id(), super::kernels::fix(distro)));
            }
        }
    }
    if !image.here && !root.join(SCRIPTS).join("job").is_file() {
        problems.push(format!(
            "the scripts of the build machine are not in {SCRIPTS}; run \
             `git clone https://github.com/LevitateOS/build-machine.git {SCRIPTS}`, or give --here to build on this computer"
        ));
    }
    if image.plan {
        return plan(root, image, &ids, &problems).map(|()| false);
    }
    if !problems.is_empty() {
        return Err(exit::missing(
            format!("the image build does not start; {} problem(s) for a person:\n{}", problems.len(), list(&problems)),
            "fix every item above, then run the build again",
        ));
    }
    if !image.here {
        machine(root, "start", &[])?;
        if image.kernel {
            kernels_there(root, image)?;
        }
    }
    let kept = if fresh::tagged(root) { None } else { fresh::retry(root, &ids)? };
    let record = if fresh::tagged(root) {
        eprintln!("[info] HEAD is a release: it is built again as it was");
        None
    } else if let Some(record) = kept {
        eprintln!("[info] a build of this commit was tried in the last 12 hours: it keeps its packages");
        Some(record)
    } else {
        renew(root, image, &ids)?
    };
    if image.here {
        fresh::require_current(root, &ids, image.without, false)?;
        return Ok(true);
    }
    build_there(root, image, record)?;
    fresh::image_built(root)?;
    Ok(false)
}

/// Refuse before anything is written when the build machine has no kernel for the image. Whether
/// it is the right one is checked there, by the build.
fn kernels_there(root: &Path, image: &Image) -> Result<()> {
    for distro in &image.distros {
        let dir = distro_contract::runs::kernel_dir(root, distro.id());
        // Recipe's outputs are in a folder only root reads.
        let test = format!("sudo -n test -e {}", quote(&dir.strip_prefix(root).unwrap_or(&dir).display().to_string()));
        let status = Command::new(root.join(SCRIPTS).join("run")).arg(test).status()?;
        if status.code() == Some(1) {
            return Err(exit::missing(
                format!("the build machine has no {} kernel, so the image build does not start", distro.id()),
                format!("{SCRIPTS}/run 'cargo xtask build kernel {} --prebuilt' (download)", distro.id()),
            ));
        }
        ensure!(status.success(), "the build machine cannot be asked for its {} kernel ({status})", distro.id());
    }
    Ok(())
}

fn list<T: std::fmt::Display>(items: &[T]) -> String {
    items.iter().map(|item| format!("  - {item}")).collect::<Vec<_>>().join("\n")
}

/// What is not the newest, asked now.
struct Found {
    /// Per distro: its packages with a newer build.
    locks: Vec<(Distro, Vec<Problem>)>,
    /// Per distro: whether its recipes' packages are not what the locks have today.
    groups: Vec<Problem>,
    moves: Vec<recipe_pins::Move>,
    prebuilts: Vec<StalePart>,
    /// What the program cannot put right.
    stops: Vec<Problem>,
    /// Something was waived for one of the distros.
    waived: bool,
}

fn look(root: &Path, image: &Image) -> Result<Found> {
    eprintln!("[step] Ask for the newest packages, programs and prebuilts");
    let named = latest::named(image.without);
    let mut found = Found { locks: vec![], groups: vec![], moves: vec![], prebuilts: vec![], stops: vec![], waived: !named.is_empty() };
    for distro in &image.distros {
        let os_id = distro_contract::load(root, distro.id())?.contract.identity.os_id;
        let (behind, group, (moves, unknown), builder) = std::thread::scope(|scope| {
            let behind = scope.spawn(|| latest::lock_problems(root, distro.id()));
            let group = scope.spawn(|| latest::group_problems(root, distro.id()));
            let pins = scope.spawn(|| recipe_pins::look(root, &os_id));
            let builder = scope.spawn(|| latest::builder_pin_problems(root, &os_id));
            let stopped = || anyhow::anyhow!("a check for {} panicked", distro.id());
            anyhow::Ok((
                behind.join().map_err(|_| stopped())?,
                group.join().map_err(|_| stopped())?,
                pins.join().map_err(|_| stopped())?,
                builder.join().map_err(|_| stopped())?,
            ))
        })?;
        // `locks` is a check that failed; `lock:NAME` is a package.
        let (packages, failed): (Vec<_>, Vec<_>) = behind.into_iter().partition(|p| p.id.starts_with("lock:"));
        found.stops.extend(failed);
        let all = packages.len();
        let left = latest::waive(packages, &named);
        if !left.is_empty() && left.len() < all {
            found.stops.push(latest::problem(
                "locks",
                format!(
                    "{}: a new lock takes every newer package, also the waived ones; waive all of them or none:\n{}",
                    distro.id(),
                    list(&left.iter().map(|p| format!("  [{}] {}", p.id, p.text)).collect::<Vec<_>>())
                ),
            ));
        } else if !left.is_empty() {
            found.locks.push((distro.clone(), left));
        }
        found.groups.extend(group);
        found.stops.extend(latest::waive(unknown.into_iter().chain(builder).collect(), &named));
        for newer in moves {
            let waived = named.iter().find(|(id, _)| *id == newer.id());
            if let Some((id, reason)) = waived {
                eprintln!("[warn] --without {id} \"{reason}\": {} stays at {}", newer.name, newer.from);
            } else if !found.moves.iter().any(|known| known.name == newer.name) {
                found.moves.push(newer);
            }
        }
    }
    found.stops.dedup_by(|a, b| a.id == b.id && a.text == b.text);
    found.prebuilts = stale_prebuilts(root, &image.distros)?;
    Ok(found)
}

/// Ours that the recipes of these systems pin at an old build.
fn stale_prebuilts(root: &Path, distros: &[Distro]) -> Result<Vec<StalePart>> {
    let ids: Vec<String> = distros.iter().map(|distro| distro.id().to_string()).collect();
    let (wanted, _) = check::wanted_pins(root, &ids)?;
    let found = crate::util::parallel::map(&wanted, |pin| check::stale_parts(root, pin));
    Ok(found.into_iter().collect::<Result<Vec<_>>>()?.into_iter().flatten().collect())
}

fn plan(root: &Path, image: &Image, ids: &[String], person: &[String]) -> Result<()> {
    let tagged = fresh::tagged(root);
    let kept = !tagged && fresh::retry(root, ids)?.is_some();
    let section = |title: &str, items: Vec<String>| {
        println!("\n{title}");
        println!("{}", if items.is_empty() { "  nothing".into() } else { list(&items) });
    };
    println!("Plan for {} (nothing is changed):", ids.join(", "));
    section("1. For a person; the build refuses until these are done:", person.to_vec());
    if tagged || kept {
        println!(
            "\n2. Nothing is made newer: {}.",
            if tagged { "HEAD is a release and is built as it was" } else { "a build of this commit was tried in the last 12 hours" }
        );
    } else {
        let found = look(root, image)?;
        section("2. Cannot be made the newest by itself; stops the build:", found.stops.iter().map(|p| format!("[{}] {}", p.id, p.text)).collect());
        let packages = found.locks.iter().flat_map(|(_, list)| list.iter().map(|p| p.text.clone())).collect();
        section("3. New package locks, for these newer packages:", packages);
        let mut groups: Vec<String> = found.groups.iter().map(|p| p.text.clone()).collect();
        if groups.is_empty() && !found.locks.is_empty() {
            groups.push("the ones that hold a package of step 3".into());
        }
        section("4. The recipes' packages, from the locks:", groups);
        section("5. Newer programs in the recipes:", found.moves.iter().map(|m| format!("{}: {} -> {}", m.name, m.from, m.to)).collect());
        let mut prebuilts: Vec<String> = found
            .prebuilts
            .iter()
            .map(|p| {
                let done = match published(&asset_url(p)) {
                    Ok(true) => "is published, only the pin moves".to_string(),
                    Ok(false) => format!("is compiled {} and published from here", if image.here { "here" } else { "on the build machine" }),
                    Err(e) => format!("cannot be asked for: {e:#}"),
                };
                format!("{} {} ({}): {} -> {}, {done}", p.family.name(), p.part, p.recipe, p.pinned, p.key.short())
            })
            .collect();
        if !found.locks.is_empty() {
            prebuilts.push("and what the new locks of step 3 change (the keys are asked again after them)".into());
        }
        section("6. Our own programs whose build is not the current one:", prebuilts);
        println!("\nSteps 3 to 6 are committed and pushed; recipes/index.json stays as it is until the release is published.");
    }
    if image.kernel && !image.here {
        println!("\nThe kernel of the image must be on the build machine; that is asked when the build starts, not by --plan.");
    }
    println!(
        "\n7. The image is built {}.",
        if image.here { "on this computer (--here)".into() } else { format!("on the build machine, as job {}", job_name()) }
    );
    Ok(())
}

/// Make everything the newest, commit and push it. The record of it for the build, unless
/// something is waived: then the build asks again.
fn renew(root: &Path, image: &Image, ids: &[String]) -> Result<Option<(String, String)>> {
    let found = look(root, image)?;
    if !found.stops.is_empty() {
        let stops: Vec<String> = found.stops.iter().map(|p| format!("[{}] {}", p.id, p.text)).collect();
        return Err(exit::missing(
            format!("the image build stops; {} item(s) could not be made the newest:\n{}", stops.len(), list(&stops)),
            "put each right and push it, or, on the owner's word, give --without ID \"REASON\" for a named lock: or pin: item; then \
             run the build again",
        ));
    }
    if !found.locks.is_empty() || !found.groups.is_empty() || !found.moves.is_empty() {
        let written = write_pins(root, image, &found);
        if let Err(error) = written {
            put_back(root, &image.distros, &found.moves);
            return Err(error.context("the image build stops; the locks and recipes are as they were"));
        }
        for (repo, what) in [("distro/builder", "Newest packages in the locks"), ("recipes", "Newest packages and programs")] {
            let files = generated(root, repo, &image.distros, &found.moves)?;
            commit(&root.join(repo), &files, &format!("{what} for the next {} image", ids.join(" and ")))?;
        }
        push_all(root, ids)?;
    }
    let stale = stale_prebuilts(root, &image.distros)?;
    if !stale.is_empty() {
        renew_prebuilts(root, image, stale, ids)?;
    }
    if found.waived { Ok(None) } else { fresh::record_pass(root, ids).map(Some) }
}

fn write_pins(root: &Path, image: &Image, found: &Found) -> Result<()> {
    for (distro, _) in &found.locks {
        base::lock(distro, false).with_context(|| format!("the newest packages of {} could not be locked", distro.id()))?;
    }
    for newer in &found.moves {
        eprintln!("[step] Move {}: {} -> {}", newer.name, newer.from, newer.to);
        recipe_pins::apply(root, newer)
            .and_then(|()| recipe_pins::try_build(root, &newer.name))
            .with_context(|| format!("program {} could not be moved from {} to {}", newer.name, newer.from, newer.to))?;
    }
    for distro in &image.distros {
        groups::groups(distro, false).with_context(|| format!("the recipes' packages for {} could not be moved", distro.id()))?;
    }
    Ok(())
}

/// The files of `repo` that [`write_pins`] writes and that differ from HEAD.
fn generated(root: &Path, repo: &str, distros: &[Distro], moves: &[recipe_pins::Move]) -> Result<Vec<String>> {
    let changed = git(&root.join(repo), &["diff", "--name-only", "HEAD"])?;
    let locks: Vec<String> = distros.iter().map(|d| format!("os-recipes/sources/{}-", d.id())).collect();
    let ours = |file: &str| match repo {
        "recipes" => {
            file.ends_with(".pins") || file == "os-facts.rhai" || moves.iter().any(|m| file.strip_suffix(".rhai") == Some(&m.name))
        }
        _ => file.ends_with("lock.rhai") && locks.iter().any(|lock| file.starts_with(lock)),
    };
    Ok(changed.lines().filter(|file| ours(file)).map(str::to_string).collect())
}

/// After a failure: the generated files back to HEAD, which they were at when this began.
fn put_back(root: &Path, distros: &[Distro], moves: &[recipe_pins::Move]) {
    for repo in ["distro/builder", "recipes"] {
        let restored = generated(root, repo, distros, moves).and_then(|files| {
            if files.is_empty() {
                return Ok(());
            }
            let mut args = vec!["checkout", "HEAD", "--"];
            args.extend(files.iter().map(String::as_str));
            git(&root.join(repo), &args).map(drop)
        });
        if let Err(error) = restored {
            eprintln!("[warn] {repo} keeps half-made changes: {error:#}");
        }
    }
}

/// Commit exactly `files`; nothing when there are none.
fn commit(dir: &Path, files: &[String], message: &str) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let mut args = vec!["commit", "--quiet", "-s", "-m", message, "--"];
    args.extend(files.iter().map(String::as_str));
    git(dir, &args)?;
    eprintln!("[ok] {}: committed {} file(s): {message}", dir.display(), files.len());
    Ok(())
}

/// Push the two submodules, then their pointers in the superproject. Never forced.
fn push_all(root: &Path, ids: &[String]) -> Result<()> {
    const PARTS: [&str; 2] = ["distro/builder", "recipes"];
    for part in PARTS {
        push(&root.join(part), part)?;
    }
    let moved = git(root, &["diff", "--name-only", "HEAD", "--", PARTS[0], PARTS[1]])?;
    let moved: Vec<String> = moved.lines().map(str::to_string).collect();
    commit(root, &moved, &format!("Newest packages and programs for the next {} image", ids.join(" and ")))?;
    push(root, "the superproject")
}

fn push(dir: &Path, name: &str) -> Result<()> {
    let head = git(dir, &["rev-parse", "HEAD"])?.trim().to_string();
    let answer = git(dir, &["ls-remote", "--symref", "origin", "HEAD"])?;
    let branch = answer
        .lines()
        .find_map(|line| line.strip_prefix("ref: ")?.split_whitespace().next())
        .with_context(|| format!("{name}: origin names no default branch"))?;
    let out = Command::new("git")
        .args(["push", "--quiet", "origin", &format!("HEAD:{branch}")])
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let why = if said.contains("[rejected]") || said.contains("fetch first") {
        "somebody else pushed to it meanwhile"
    } else {
        "the push failed"
    };
    Err(exit::missing(
        format!("{name}: {why}, so the image build stops. The new pins are in its commit {}, not pushed:\n{}", &head[..12], said.trim()),
        format!("in {}: `git pull --rebase origin HEAD`, look at the result, push it (of a submodule also its pointer in the superproject), then run the build again", dir.display()),
    ))
}

fn asset_url(part: &StalePart) -> String {
    format!(
        "https://github.com/LevitateOS/prebuilt/releases/download/{}-{}/{}",
        part.family.name(),
        part.key.short(),
        part.asset
    )
}

/// Whether a build is published at `url`. Another answer than yes or no is an error.
fn published(url: &str) -> Result<bool> {
    let out = Command::new("curl")
        .args(["-sSIL", "--retry", "2", "--max-time", "60", "-o", "/dev/null", "-w", "%{http_code}", url])
        .output()?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "200" => Ok(true),
        "404" => Ok(false),
        code => bail!("asking for {url}: answer {code} {}", String::from_utf8_lossy(&out.stderr).trim()),
    }
}

/// Our programs with a new key: compiled where the image is built, published from here, pinned.
fn renew_prebuilts(root: &Path, image: &Image, stale: Vec<StalePart>, ids: &[String]) -> Result<()> {
    use distro_builder::cli::Command as Builder;
    let mut missing = Vec::new();
    for part in &stale {
        if !published(&asset_url(part))? {
            missing.push(part);
        }
    }
    let of = |part: &StalePart| (part.family.name().to_string(), part.part.to_string());
    if !missing.is_empty() && image.here {
        for part in &missing {
            let (family, name) = of(part);
            crate::util::distro_builder::run(root, &Builder::PrebuiltBuild { family, name, distro: None })?;
        }
    } else if !missing.is_empty() {
        let builds: Vec<String> =
            missing.iter().map(|p| format!("cargo xtask prebuilt build {} {}", p.family.name(), p.part)).collect();
        sync(root)?;
        job(root, PREBUILTS_JOB, &builds.join(" && ")).context("a program of ours could not be compiled, so the image build stops")?;
        for part in &missing {
            let dir = distro_builder::prebuilt::entry_dir(root, part.family, &part.key);
            let rel = dir.strip_prefix(root).unwrap_or(&dir).display().to_string();
            machine(root, "get", &[&rel]).with_context(|| {
                format!("the build machine has no {} {} at the key this computer computes", part.family.name(), part.part)
            })?;
        }
    }
    for part in &missing {
        let (family, name) = of(part);
        crate::util::distro_builder::run_unprivileged(root, &Builder::PrebuiltPublish { family, name, distro: None })?;
    }
    let mut recipes: Vec<&str> = Vec::new();
    let result = (|| -> Result<()> {
        for part in &stale {
            pin(root, part)?;
            if !recipes.contains(&part.recipe) {
                recipes.push(part.recipe);
            }
        }
        for recipe in &recipes {
            let name = recipe.trim_start_matches("recipes/").trim_end_matches(".rhai");
            recipe_pins::bump_version(root, name)?;
            recipe_pins::try_build(root, name)?;
        }
        Ok(())
    })();
    // The recipe and, when its version is there, its pins.
    let dir = root.join("recipes");
    let changed = git(&dir, &["diff", "--name-only", "HEAD"])?;
    let files: Vec<String> = changed
        .lines()
        .filter(|file| stale.iter().any(|p| p.recipe.trim_start_matches("recipes/").split('.').next() == file.split('.').next()))
        .map(str::to_string)
        .collect();
    if let Err(error) = result {
        let mut args = vec!["checkout", "HEAD", "--"];
        args.extend(files.iter().map(String::as_str));
        if !files.is_empty() {
            git(&dir, &args)?;
        }
        return Err(error.context("the image build stops; the recipes are as they were"));
    }
    commit(&dir, &files, &format!("Our newest programs for the next {} image", ids.join(" and ")))?;
    push_all(root, ids)?;
    let left = stale_prebuilts(root, &image.distros)?;
    ensure!(left.is_empty(), "the recipes still pin an old build of {}", left.iter().map(|p| p.part).collect::<Vec<_>>().join(", "));
    Ok(())
}

/// Point the recipe at the published build of the part's key, with the checksum of what is there.
fn pin(root: &Path, part: &StalePart) -> Result<()> {
    let path = root.join(part.recipe);
    let text = std::fs::read_to_string(&path)?;
    let url = asset_url(part);
    let folder = tempfile::tempdir()?;
    // GitHub answers 404 for a new asset for up to a few minutes.
    let since = std::time::Instant::now();
    let (sha, _) = loop {
        match recipe_pins::download(&url, folder.path()) {
            Err(_) if since.elapsed().as_secs() < 600 => std::thread::sleep(std::time::Duration::from_secs(10)),
            result => break result?,
        }
    };
    let odd = || format!("{} does not have the address and sha256 of {} in the usual form", part.recipe, part.asset);
    let end = text.find(&format!("/{}\"", part.asset)).with_context(odd)? + 1 + part.asset.len();
    let start = text[..end].rfind("https://").with_context(odd)?;
    let digest = end + text[end..].find("sha256: \"").with_context(odd)? + "sha256: \"".len();
    ensure!(text.get(digest + 64..digest + 65) == Some("\""), odd());
    std::fs::write(&path, format!("{}{url}{}{sha}{}", &text[..start], &text[end..digest], &text[digest + 64..]))?;
    Ok(())
}

/// One of the build machine's scripts, with its output shown.
fn machine(root: &Path, script: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(root.join(SCRIPTS).join(script)).args(args).status().with_context(|| format!("running {SCRIPTS}/{script}"))?;
    ensure!(status.success(), "{SCRIPTS}/{script} {} failed ({status})", args.first().unwrap_or(&""));
    Ok(())
}

/// The build machine at HEAD, which is pushed.
fn sync(root: &Path) -> Result<()> {
    eprintln!("[step] Bring the build machine to this commit");
    machine(root, "sync", &[git(root, &["rev-parse", "HEAD"])?.trim()])
}

/// Run a job on the build machine and wait for its end.
fn job(root: &Path, name: &str, command: &str) -> Result<()> {
    machine(root, "job", &[name, command])?;
    eprintln!("[info] job {name} runs on the build machine, also without this connection; look with {SCRIPTS}/job {name}");
    machine(root, "job", &[name, "--wait"])
        .with_context(|| format!("job {name} failed or the connection ended; `{SCRIPTS}/job {name} --wait` says which, its log is ~/jobs/{name}.log there"))
}

/// The build as it was asked for, without what is only for this computer.
fn arguments() -> Vec<String> {
    std::env::args().skip(1).filter(|arg| arg != "--here" && arg != "--plan").collect()
}

/// `build-release-levitate`, from the words before the first flag; `all` for `--all`.
fn job_name() -> String {
    let args = arguments();
    let mut words: Vec<&str> = args.iter().map(String::as_str).take_while(|arg| !arg.starts_with('-')).collect();
    if args.iter().any(|arg| arg == "--all") {
        words.push("all");
    }
    words.join("-")
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn build_there(root: &Path, image: &Image, record: Option<(String, String)>) -> Result<()> {
    sync(root)?;
    let build = format!("cargo xtask {}", arguments().iter().map(|arg| quote(arg)).collect::<Vec<_>>().join(" "));
    // With what was asked here, a push or a new package of the next minutes does not stop it.
    let command = match record {
        Some((file, text)) => format!(
            "mkdir -p .git/levitate-newest && printf %s {} > .git/levitate-newest/{file} && {build}",
            quote(&text)
        ),
        None => build,
    };
    let name = job_name();
    job(root, &name, &command)?;
    println!("built on the build machine: {}", image.distros.iter().map(|d| d.id()).collect::<Vec<_>>().join(", "));
    let out = Command::new(root.join(SCRIPTS).join("run")).arg(format!("grep -a '^built: ' ~/jobs/{name}.log")).output()?;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let path = PathBuf::from(line.trim_start_matches("built: "));
        // An ISO is taken with the folder of its run, which publishing needs.
        let folder = if path.extension().is_some() { path.parent().unwrap_or(&path) } else { &path };
        let rel = folder.strip_prefix(root).unwrap_or(folder);
        println!("  {}\n    get it: {SCRIPTS}/get {}", path.display(), rel.display());
    }
    Ok(())
}
