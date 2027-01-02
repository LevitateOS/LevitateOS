//! `check`: the quick sweep before committing. Every step runs and is reported, so one
//! failure does not hide the others; a step whose tool is missing is skipped and named.

use anyhow::{Context, Result, anyhow, bail, ensure};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::util::parallel;

/// The scripts a JavaScript workspace package may define for the sweep; it runs each
/// one the package defines, in this order.
pub const PACKAGE_SCRIPTS: &[&str] = &["typecheck", "lint", "format:check"];

/// The two shells a guest `#!/bin/sh` script runs under: bash on LevitateOS and
/// busybox ash on AcornOS.
const GUEST_SHELLS: &[(&str, &[&str])] = &[("bash", &["--posix", "-n"]), ("busybox", &["sh", "-n"])];

/// Submodules the licence step leaves out on purpose (path as in `.gitmodules`), each with a
/// comment saying why. Empty: every submodule carries a licence.
const LICENCE_CHECK_SKIP: &[&str] = &[];

/// The recab contract check's override: set to `1` to run the sweep without it
/// (docs/production-readiness-designs/24-recab-contract-and-testing-hooks.md, D1).
const RECAB_CONTRACT_SKIP: &str = "RECAB_CONTRACT_CHECK_SKIP";

/// The overrides the privacy-host check honours (25-docs-website-truth.md, D12).
const PRIVACY_HOST_SKIP: &str = "PRIVACY_HOST_CHECK_SKIP";

/// The environment variables recab may read: file, function, variable. A new read is a new
/// contract fact: name it in `tools/recab/REQUIREMENTS.md` and add it here.
const RECAB_ENV_ALLOWLIST: &[(&str, &str, &str)] = &[
    ("tools/recab/src/update.rs", "find_on_path", "PATH"),
    ("tools/recab/src/update.rs", "fetch", "RECUPDATE_CACHE_DIR"),
    ("tools/recab/src/target.rs", "inherited_lock", "RECAB_LOCK_FD"),
    ("tools/recab/src/enter.rs", "pass_terminal_env", "TERM"),
    ("tools/recab/src/enter.rs", "pass_terminal_env", "LANG"),
];

/// The repositories the JavaScript packages are in, and the root's files their scripts read.
/// With docs/content's generated index they are all that those scripts depend on; the installed
/// packages are what `bun.lock` names.
const JS_FOLDERS: &[&str] = &["docs/content", "docs/website", "tools/tui"];
const JS_ROOT_FILES: &[&str] = &["package.json", "bun.lock", ".oxlintrc.json", ".oxfmtrc.json"];

/// `again`: run the package scripts also when they passed for the same files. `distros`: the
/// systems whose prebuilts must be current; with none, only the ones every system shares must be,
/// and an old one of a single system is a note.
pub fn run(again: bool, distros: &[String]) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let mut sweep = Sweep::default();

    // Clippy below typechecks the whole workspace; a separate full
    // `cargo check` paid that typecheck twice. Plain check remains for
    // levitate-recipe, which clippy excludes (its own repo lints it).
    sweep.step(
        "cargo check -p levitate-recipe --all-targets",
        command(
            &root,
            "cargo",
            &["check", "-q", "-p", "levitate-recipe", "--all-targets"],
        ),
    );
    // tools/recipe is linted by its own repo; recmcp's own check below runs
    // clippy for both its builds, so leave it out here.
    sweep.step(
        "cargo clippy --workspace --all-targets",
        command(
            &root,
            "cargo",
            &[
                "clippy",
                "-q",
                "--workspace",
                "--all-targets",
                "--exclude",
                "levitate-recipe",
                "--exclude",
                "recmcp",
                "--",
                "-D",
                "warnings",
            ],
        ),
    );
    sweep.step(
        "recmcp: clippy, build and skills for container and system builds",
        command(&root, "sh", &["tools/recmcp/scripts/check.sh"]),
    );
    sweep.step("every submodule carries a licence", submodule_licences(&root));
    // Every `uses:` of a workflow is pinned by commit (docs/production-readiness-designs/
    // 21-testing-and-ci.md, part 1a); a shared workflow pinned to an old superproject commit
    // is a note, not a failure.
    match crate::tasks::pins::check(&root) {
        Ok(notes) => {
            sweep.step("workflow actions pinned by commit", Ok(()));
            for note in notes {
                sweep.note(&note);
            }
        }
        Err(e) => sweep.step("workflow actions pinned by commit", Err(e)),
    }
    sweep.step(
        "package script ledgers (distro/package-scripts) fit the locks",
        crate::tasks::package_scripts::check_ledgers(&root),
    );
    match wanted_pins(&root, distros) {
        Ok((wanted, others)) => {
            for (pin, result) in wanted.iter().zip(parallel::map(&wanted, |pin| prebuilt_pins(&root, pin))) {
                sweep.step(pin.name, result);
            }
            if distros.is_empty() {
                for error in parallel::map(&others, |pin| prebuilt_pins(&root, pin)).into_iter().filter_map(Result::err) {
                    sweep.note(&format!("{error:#}. The next image build of that system does this by itself"));
                }
            }
        }
        Err(e) => sweep.step("the prebuilts the recipes pin", Err(e)),
    }
    sweep.step("testing/gate.toml: every consumer follows its producer", crate::tasks::gate::check_matrix(&root));
    if let Some(note) = crate::tasks::gate::last_note() {
        sweep.note(&note);
    }
    // recab's contract and the connections the system makes by itself: both read files, so
    // both run in a fresh checkout without a build.
    if skip_requested(RECAB_CONTRACT_SKIP) {
        sweep.note(&format!("recab contract check skipped: {RECAB_CONTRACT_SKIP} is set"));
    } else {
        sweep.step(
            "recab contract (tools/recab/REQUIREMENTS.md §2 against src/main.rs, environment reads)",
            recab_contract(&root),
        );
    }
    if skip_requested(PRIVACY_HOST_SKIP) {
        sweep.note(&format!("privacy-host check skipped: {PRIVACY_HOST_SKIP} is set"));
    } else {
        sweep.step("privacy page names the hosts the system contacts", privacy_hosts(&root));
    }
    let scripts = guest_scripts(&root);
    for &(shell, args) in GUEST_SHELLS {
        let name = format!("guest scripts parse ({shell} {})", args.join(" "));
        if which::which(shell).is_ok() {
            sweep.step(&name, scripts.as_ref().map_err(clone_error).and_then(|s| parse_all(shell, args, s)));
        } else {
            // Without the target shell the host's sh still catches syntax errors.
            sweep.note(&format!("{name}: {shell} is not installed; parsed with the host's sh -n instead"));
            sweep.step(
                &format!("guest scripts parse (sh -n, for {shell})"),
                scripts.as_ref().map_err(clone_error).and_then(|s| parse_all("sh", &["-n"], s)),
            );
        }
    }

    let js_steps = [
        "bun install --frozen-lockfile",
        "generated files current",
        "docs content builds",
        "workspace package scripts",
    ];
    if which::which("bun").is_err() {
        for name in js_steps {
            sweep.skip(name, "bun is not installed");
        }
    } else {
        sweep.step(js_steps[0], install_js_workspace(&root));
        sweep.step(js_steps[1], crate::tasks::generate::run(true));
        // Its generated index is imported by the packages checked below.
        sweep.step(js_steps[2], command(&root.join("docs/content"), "bun", &["run", "build"]));
        match workspace_packages(&root) {
            Err(e) => sweep.step(js_steps[3], Err(e)),
            Ok(packages) => {
                let failed = sweep.failed.len();
                let mut jobs = Vec::new();
                // Unreadable means unknown: then the scripts run and nothing is recorded.
                let files = js_files_digest(&root, &packages).ok();
                let record = crate::util::repo::cargo_target_dir(&root).join("js-scripts-passed");
                let passed = std::fs::read_to_string(&record).ok();
                let same = !again && files.is_some() && passed == files;
                for dir in packages {
                    let name = dir.strip_prefix(&root).unwrap_or(&dir).display().to_string();
                    let defined = match package_scripts(&dir) {
                        Ok(defined) => defined,
                        Err(e) => {
                            sweep.step(&format!("scripts of {name}"), Err(e));
                            continue;
                        }
                    };
                    for script in PACKAGE_SCRIPTS.iter().filter(|s| defined.iter().any(|d| d == *s)) {
                        jobs.push((format!("{script} {name}"), dir.clone(), *script));
                    }
                }
                if same {
                    jobs.clear();
                    sweep.step("workspace package scripts passed before for the same files (--again runs them)", Ok(()));
                }
                // An earlier pass says nothing once they run again and fail.
                if !same
                    && let Err(e) = std::fs::remove_file(&record)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    sweep.step("removing the record of the package scripts", Err(e.into()));
                }
                let results = parallel::map(&jobs, |(_, dir, script)| command(dir, "bun", &["run", script]));
                let ran = !jobs.is_empty();
                for ((name, ..), result) in jobs.iter().zip(results) {
                    sweep.step(name, result);
                }
                // Not when a file changed while they ran.
                if ran
                    && sweep.failed.len() == failed
                    && let Some(files) = files
                    && workspace_packages(&root).and_then(|now| js_files_digest(&root, &now)).is_ok_and(|now| now == files)
                {
                    let _ = std::fs::write(&record, files);
                }
            }
        }
    }

    sweep.finish()
}

#[derive(Default)]
struct Sweep {
    failed: Vec<String>,
    skipped: Vec<String>,
    notes: Vec<String>,
}

impl Sweep {
    fn step(&mut self, name: &str, result: Result<()>) {
        match result {
            Ok(()) => eprintln!("[ok]   {name}"),
            Err(e) => {
                eprintln!("[FAIL] {name}: {e:#}");
                self.failed.push(name.to_string());
            }
        }
    }

    fn skip(&mut self, name: &str, why: &str) {
        eprintln!("[skip] {name}: {why}");
        self.skipped.push(name.to_string());
    }

    fn note(&mut self, text: &str) {
        self.notes.push(text.to_string());
    }

    fn finish(self) -> Result<()> {
        for note in &self.notes {
            eprintln!("note: {note}");
        }
        if !self.failed.is_empty() {
            bail!("{} check(s) failed: {}", self.failed.len(), self.failed.join(", "));
        }
        if !self.skipped.is_empty() {
            return Err(crate::util::exit::missing(
                format!("{} check(s) skipped: {}", self.skipped.len(), self.skipped.join(", ")),
                "install bun (https://bun.sh)",
            ));
        }
        Ok(())
    }
}

type PrebuiltPin = (&'static str, &'static str, distro_builder::prebuilt::Family, &'static [(&'static str, &'static str)]);

/// The recipes that pin a prebuilt of ours, as the check names them: the step's name, the recipe,
/// the prebuilt family, and each distro's asset. `check` and every image build read this one list,
/// through [`wanted_pins`].
///
/// The desktop apps the ISO installs through Recipe (rec-apps) come from a pinned prebuilt
/// release; a pin behind the current tools/gui tree would silently ship older apps than the
/// base-built ones. Publishing a new prebuilt and moving the pins is part of changing the apps
/// (DSK2-01). The login screen (login-screen.rhai) and the XLibre display server (xlibre.rhai)
/// are pinned the same way. So is recfirewall (firewall.rhai), one archive for every distro: its
/// row names the tool where the others name a distro.
pub const PREBUILT_PINS: &[PrebuiltPin] = &[
    (
        "rec-apps pins the current desktop-apps prebuilt keys",
        "recipes/rec-apps.rhai",
        distro_builder::prebuilt::Family::DesktopApps,
        &[("levitate", "desktop-apps-levitate.tar.gz"), ("acorn", "desktop-apps-acorn.tar.gz")],
    ),
    (
        "rec-apps-bloodloss pins the current BLOODLOSS desktop-apps prebuilt key",
        "recipes/rec-apps-bloodloss.rhai",
        distro_builder::prebuilt::Family::DesktopApps,
        &[("bloodloss", "desktop-apps-bloodloss.tar.gz")],
    ),
    (
        "login-screen pins the current login-screen prebuilt keys",
        "recipes/login-screen.rhai",
        distro_builder::prebuilt::Family::LoginScreen,
        &[("levitate", "login-screen-levitate.tar.gz"), ("acorn", "login-screen-acorn.tar.gz")],
    ),
    (
        "login-screen-bloodloss pins the current BLOODLOSS login-screen prebuilt key",
        "recipes/login-screen-bloodloss.rhai",
        distro_builder::prebuilt::Family::LoginScreen,
        &[("bloodloss", "login-screen-bloodloss.tar.gz")],
    ),
    (
        "recsecret pins the current recsecret prebuilt keys",
        "recipes/recsecret.rhai",
        distro_builder::prebuilt::Family::Recsecret,
        &[("levitate", "recsecret-levitate.tar.gz"), ("acorn", "recsecret-acorn.tar.gz")],
    ),
    (
        "xlibre pins the current display-server prebuilt key",
        "recipes/xlibre.rhai",
        distro_builder::prebuilt::Family::DisplayServer,
        &[("acorn", "display-server-acorn.tar.gz")],
    ),
    (
        "firewall pins the current recfirewall prebuilt key",
        "recipes/firewall.rhai",
        distro_builder::prebuilt::Family::Tools,
        &[("recfirewall", "tools-recfirewall.tar.gz")],
    ),
    (
        "firewall-bloodloss pins the current Blood firewall prebuilt key",
        "recipes/firewall-bloodloss.rhai",
        distro_builder::prebuilt::Family::Blood,
        &[("firewall", "blood-firewall.tar.gz")],
    ),
    (
        "web-console pins the current recweb prebuilt key",
        "recipes/web-console.rhai",
        distro_builder::prebuilt::Family::Tools,
        &[("recweb", "tools-recweb.tar.gz")],
    ),
    (
        "web-console-bloodloss pins the current Blood web prebuilt key",
        "recipes/web-console-bloodloss.rhai",
        distro_builder::prebuilt::Family::Blood,
        &[("web", "blood-web.tar.gz")],
    ),
];

/// A row of [`PREBUILT_PINS`] with only some of its assets.
pub struct Pin {
    name: &'static str,
    recipe: &'static str,
    family: distro_builder::prebuilt::Family,
    assets: Vec<(&'static str, &'static str)>,
}

/// [`PREBUILT_PINS`] in two: what a system of `distros` installs (with no distro: what every
/// system installs), and the rest. An asset named for a distro is that distro's; a tool belongs
/// to the systems its recipe names.
pub fn wanted_pins(root: &Path, distros: &[String]) -> Result<(Vec<Pin>, Vec<Pin>)> {
    let os_ids = |ids: &[String]| -> Result<Vec<String>> {
        ids.iter().map(|id| Ok(distro_contract::load(root, id)?.contract.identity.os_id)).collect()
    };
    let (every, asked) = (os_ids(&distro_contract::distro_ids(root))?, os_ids(distros)?);
    let (mut wanted, mut others) = (Vec::new(), Vec::new());
    for &(name, recipe, family, assets) in PREBUILT_PINS {
        let text = std::fs::read_to_string(root.join(recipe)).with_context(|| format!("reading {recipe}"))?;
        let systems = crate::tasks::base::declared_systems(&text);
        let has = |os_id: &String| systems.is_empty() || systems.contains(os_id);
        let tool = matches!(family, distro_builder::prebuilt::Family::Tools | distro_builder::prebuilt::Family::Blood);
        let (yes, no): (Vec<_>, Vec<_>) = assets.iter().copied().partition(|(part, _)| match (tool, distros.is_empty()) {
            (true, true) => every.iter().all(has),
            (true, false) => asked.iter().any(has),
            (false, _) => distros.iter().any(|distro| distro == part),
        });
        for (assets, list) in [(yes, &mut wanted), (no, &mut others)] {
            if !assets.is_empty() {
                list.push(Pin { name, recipe, family, assets });
            }
        }
    }
    Ok((wanted, others))
}

/// One archive of ours that a recipe pins at an older key than the tree has now.
pub struct StalePart {
    pub recipe: &'static str,
    pub family: distro_builder::prebuilt::Family,
    /// The distro, or the tool.
    pub part: &'static str,
    pub asset: &'static str,
    pub pinned: String,
    pub key: distro_builder::prebuilt::Key,
}

/// The recipe (a file under the repo root) must pin, per distro (or tool), the prebuilt release of
/// the family that the current tree keys to. The pin in each SOURCES url is
/// `<family>-<key16>`, written before the distro's `asset` name. The ones that pin another.
pub fn stale_parts(root: &Path, pin: &Pin) -> Result<Vec<StalePart>> {
    let &Pin { recipe, family, ref assets, .. } = pin;
    let text = std::fs::read_to_string(root.join(recipe)).with_context(|| format!("reading {recipe}"))?;
    let name = family.name();
    let prefix = format!("{name}-");
    // Computing a key vendors a crate source closure, which is slow: one thread per distro.
    let currents: Vec<Result<distro_builder::prebuilt::Key>> = std::thread::scope(|scope| {
        let keys: Vec<_> = assets
            .iter()
            .map(|(distro, _)| scope.spawn(|| distro_builder::prebuilt::key_for(root, family, distro, None)))
            .collect();
        keys.into_iter().map(|key| key.join().unwrap_or_else(|_| Err(anyhow!("computing the key panicked")))).collect()
    });
    let mut stale = Vec::new();
    for ((distro, asset), current) in assets.iter().zip(currents) {
        // As the end of an address: a comment can name the asset too.
        let at = text
            .find(&format!("/{asset}\""))
            .with_context(|| format!("{recipe} has no {asset} source"))?;
        let before = &text[..at];
        let key_at = before
            .rfind(&prefix)
            .with_context(|| format!("{recipe}'s {asset} source names no {name} key"))?
            + prefix.len();
        let pinned = before
            .get(key_at..key_at + 16)
            .with_context(|| format!("{recipe}'s {asset} source names no 16-digit key"))?;
        let current = current?;
        if pinned != current.short() {
            stale.push(StalePart { recipe, family, part: distro, asset, pinned: pinned.to_string(), key: current });
        }
    }
    Ok(stale)
}

/// Refuse a recipe with a [`StalePart`].
pub fn prebuilt_pins(root: &Path, pin: &Pin) -> Result<()> {
    let recipe = pin.recipe;
    let stale = stale_parts(root, pin)?;
    if stale.is_empty() {
        return Ok(());
    }
    let name = pin.family.name();
    let publish: Vec<String> =
        stale.iter().map(|part| format!("`cargo xtask prebuilt publish {name} {}`", part.part)).collect();
    let stale: Vec<String> =
        stale.iter().map(|part| format!("{}: pinned {}, current {}", part.part, part.pinned, part.key.short())).collect();
    bail!(
        "{recipe} pins a stale {name} prebuilt ({}). Publish the current one ({}) and move the SOURCES pins in {recipe} to the new keys",
        stale.join("; "),
        publish.join(" and ")
    )
}

fn clone_error(e: &anyhow::Error) -> anyhow::Error {
    anyhow!("{e:#}")
}

/// Every submodule path in `.gitmodules` holds `LICENSE-MIT` and `LICENSE-APACHE` (the
/// project's licence) or one `LICENSE` (a repo under its own licence, as Ginux), unless it is in
/// [`LICENCE_CHECK_SKIP`] (docs/production-readiness-designs/06-repo-licences-and-trademark.md, C).
fn submodule_licences(root: &Path) -> Result<()> {
    let text = std::fs::read_to_string(root.join(".gitmodules")).context("reading .gitmodules")?;
    let mut failures = Vec::new();
    for line in text.lines() {
        let Some(path) = line.trim().strip_prefix("path").map(|rest| rest.trim_start()) else { continue };
        let Some(path) = path.strip_prefix('=').map(str::trim) else { continue };
        if LICENCE_CHECK_SKIP.contains(&path) {
            continue;
        }
        let dir = root.join(path);
        if !dir.join(".git").exists() {
            failures.push(format!(
                "{path} is not checked out, so its licence cannot be checked; run git submodule update --init {path}"
            ));
            continue;
        }
        let dual = dir.join("LICENSE-MIT").is_file() && dir.join("LICENSE-APACHE").is_file();
        if !dual && !dir.join("LICENSE").is_file() {
            failures.push(format!(
                "{path} has no licence file. Copy LICENSE-MIT and LICENSE-APACHE from tools/recab\n\
                 (the project's licence), or add the repo's own LICENSE if it is a different project.\n\
                 To skip a repo on purpose, add its path to LICENCE_CHECK_SKIP in xtask/src/tasks/check.rs."
            ));
        }
    }
    if !failures.is_empty() {
        bail!("{}", failures.join("\n"));
    }
    Ok(())
}

/// Whether a check's override variable is set to `1`.
fn skip_requested(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| value.to_string_lossy() == "1")
}

// ---------------------------------------------------------------------------------------
// recab's contract (24, D1)

/// The subcommands and global flags recab's clap definitions declare.
#[derive(Default)]
struct ClapSurface {
    commands: BTreeSet<String>,
    global_flags: BTreeSet<String>,
}

/// The subcommands and global flags `REQUIREMENTS.md` §2 lists.
#[derive(Default)]
struct DocumentedSurface {
    commands: BTreeSet<String>,
    global_flags: BTreeSet<String>,
}

/// `cargo xtask check`'s recab contract step: every command and global flag in
/// `tools/recab/REQUIREMENTS.md` §2 exists in the clap definitions, nothing exists only in
/// code, and `tools/recab/src` reads only the allowlisted environment variables
/// (docs/production-readiness-designs/24-recab-contract-and-testing-hooks.md, D1).
fn recab_contract(root: &Path) -> Result<()> {
    let main = root.join("tools/recab/src/main.rs");
    let source = std::fs::read_to_string(&main).with_context(|| format!("reading {}", main.display()))?;
    let requirements_path = root.join("tools/recab/REQUIREMENTS.md");
    let requirements = std::fs::read_to_string(&requirements_path)
        .with_context(|| format!("reading {}", requirements_path.display()))?;
    let code = clap_surface(&source)?;
    let documented = documented_surface(&requirements)?;
    let mut problems = Vec::new();
    for command in &code.commands {
        if !documented.commands.contains(command) {
            problems.push(format!(
                "tools/recab/src/main.rs declares 'recab {command}', which tools/recab/REQUIREMENTS.md §2 does not \
                 list. Add it to §2 in the same commit (a row, and the requirement it follows), or set \
                 {RECAB_CONTRACT_SKIP}=1 with the reason."
            ));
        }
    }
    for command in &documented.commands {
        if !code.commands.contains(command) {
            problems.push(format!(
                "tools/recab/REQUIREMENTS.md §2 lists 'recab {command}', which tools/recab/src/main.rs does not \
                 declare. Remove the row, or declare the command; every command in the contract exists."
            ));
        }
    }
    for flag in &code.global_flags {
        if !documented.global_flags.contains(flag) {
            problems.push(format!(
                "tools/recab/src/main.rs declares the global flag '--{flag}', which tools/recab/REQUIREMENTS.md \
                 §2's global flags table does not list. Add it there, or set {RECAB_CONTRACT_SKIP}=1 with the reason."
            ));
        }
    }
    for flag in &documented.global_flags {
        if !code.global_flags.contains(flag) {
            problems.push(format!(
                "tools/recab/REQUIREMENTS.md §2 lists the global flag '--{flag}', which tools/recab/src/main.rs \
                 does not declare. Remove the row, or declare the flag; every flag in the contract exists."
            ));
        }
    }
    problems.extend(recab_environment_reads(root)?);
    ensure!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// `name` in kebab-case, as clap derives it: `OtherCheck` and `machine_events` become
/// `other-check` and `machine-events`.
fn kebab(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c == '_' {
            out.push('-');
        } else if c.is_ascii_uppercase() {
            if !out.is_empty() {
                out.push('-');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// The lines of a `struct X {` or `enum X {` definition, without its braces: from the header
/// to the first line that is only `}`.
fn definition<'a>(lines: &'a [&'a str], header: &str) -> Option<&'a [&'a str]> {
    let start = lines.iter().position(|line| line.trim_start().starts_with(header))?;
    let end = lines[start + 1..].iter().position(|line| line.trim() == "}")? + start + 1;
    Some(&lines[start + 1..end])
}

/// The commands and global flags `main.rs` declares (`struct Cli`, recursively into the
/// nested subcommand enums).
fn clap_surface(source: &str) -> Result<ClapSurface> {
    let lines: Vec<&str> = source.lines().collect();
    let mut surface = ClapSurface::default();
    let cli = definition(&lines, "struct Cli {").context("tools/recab/src/main.rs has no `struct Cli {`")?;
    let mut global = false;
    for line in cli {
        let text = line.trim();
        if text.starts_with("//") || text.is_empty() {
            continue;
        }
        if text.starts_with("#[") {
            global = text.contains("global");
            continue;
        }
        let Some((name, _)) = text.split_once(':') else { continue };
        let name = name.trim();
        if global && !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            surface.global_flags.insert(kebab(name));
        }
        global = false;
    }
    commands_in(&lines, "Command", "", &mut surface)?;
    Ok(surface)
}

/// The variants of `enum {enum_name}` as commands under `prefix`, recursing into the field a
/// `#[command(subcommand)]` attribute marks. An `Option<X>` subcommand may be left out, so the
/// variant is then a command by itself too.
fn commands_in(lines: &[&str], enum_name: &str, prefix: &str, surface: &mut ClapSurface) -> Result<()> {
    let header = format!("enum {enum_name} {{");
    let Some(block) = definition(lines, &header) else {
        bail!("tools/recab/src/main.rs has no `{header}`");
    };
    let mut index = 0;
    while index < block.len() {
        let text = block[index].trim_start();
        index += 1;
        if text.starts_with("//") || text.starts_with("#[") || text.starts_with('}') {
            continue;
        }
        let Some(word) = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .find(|word| !word.is_empty())
        else {
            continue;
        };
        if !word.starts_with(|c: char| c.is_ascii_uppercase()) {
            continue;
        }
        let name = if prefix.is_empty() {
            kebab(word)
        } else {
            format!("{prefix} {}", kebab(word))
        };
        // A variant with fields: find the one a #[command(subcommand)] marks.
        let mut field = None;
        if text.contains('{') {
            let mut pending = false;
            while index < block.len() {
                let inner = block[index].trim_start();
                index += 1;
                if inner.starts_with('}') {
                    break;
                }
                if inner.is_empty() || inner.starts_with("//") {
                    continue;
                }
                if inner.starts_with("#[") {
                    pending = inner.contains("subcommand");
                    continue;
                }
                if pending {
                    pending = false;
                    field = inner
                        .split_once(':')
                        .map(|(_, ty)| ty.trim().trim_end_matches(',').trim().to_owned());
                }
            }
        }
        match field {
            // A group of subcommands, as `settings`: the commands are below it.
            Some(field) => {
                let optional = field.strip_prefix("Option<").and_then(|ty| ty.strip_suffix('>'));
                if optional.is_some() {
                    surface.commands.insert(name.clone());
                }
                commands_in(lines, optional.unwrap_or(&field), &name, surface)?;
            }
            None => {
                surface.commands.insert(name);
            }
        }
    }
    Ok(())
}

/// The commands and global flags `REQUIREMENTS.md` §2 lists. A command row reads
/// `| \`recab <command> [flags]\` | … |`; a global flag row is `| \`--<flag>\` | … |`.
/// Optional subcommands follow their command as `[<sub> \| <sub> N]`: the row lists the bare
/// command and each of them.
fn documented_surface(requirements: &str) -> Result<DocumentedSurface> {
    let mut section = Vec::new();
    let mut inside = false;
    for (number, line) in requirements.lines().enumerate() {
        if line.starts_with("## ") {
            if inside {
                break;
            }
            inside = line.starts_with("## 2.");
            continue;
        }
        if inside {
            section.push((number + 1, line));
        }
    }
    ensure!(!section.is_empty(), "tools/recab/REQUIREMENTS.md has no `## 2. Commands` section");
    let mut documented = DocumentedSurface::default();
    for (number, line) in section {
        let text = line.trim();
        if !text.starts_with('|') {
            continue;
        }
        // `\|` is a pipe inside a cell, not the end of it.
        let row = text.trim_start_matches('|').replace("\\|", "\u{1f}");
        let Some(cell) = row.split('|').next() else { continue };
        let cell = cell.replace('\u{1f}', "|");
        let cell = cell.trim().trim_matches('`').trim();
        // Table headers and separators sit beside the documented rows; everything else in §2
        // must be a command or a flag row, so a malformed row cannot escape the doc check.
        if cell.is_empty()
            || cell == "Command"
            || cell == "Flag"
            || cell.chars().all(|c| c == '-' || c == ':')
        {
            continue;
        }
        if let Some(flag) = cell.strip_prefix("--") {
            let name = flag
                .split(|c: char| c.is_whitespace() || c == '=' || c == '[')
                .next()
                .unwrap_or_default();
            if name.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                documented.global_flags.insert(name.to_owned());
            } else {
                bail!(
                    "tools/recab/REQUIREMENTS.md:{number} §2 has the row `| {cell} |`, whose flag cannot be read; \
                     write it as `--<flag>`"
                );
            }
            continue;
        }
        let Some(rest) = cell.strip_prefix("recab ") else {
            bail!(
                "tools/recab/REQUIREMENTS.md:{number} §2 has the row `| {cell} |`, which is neither a `recab \
                 <command>` nor a `--<flag>`; write it as `recab <command> [flags]` or `--<flag>`"
            );
        };
        let words = command_words(rest);
        ensure!(
            !words.is_empty(),
            "tools/recab/REQUIREMENTS.md §2 has the row `| {cell} |`, whose command cannot be read; write it as \
             `recab <command> [flags]`"
        );
        let command = words.join(" ");
        // A bracket right after the command that starts with a lowercase word holds optional
        // subcommands; flags start with `-`, values with a capital.
        if let Some((before, after)) = rest.split_once('[')
            && before.split_whitespace().eq(words.iter().copied())
            && after.starts_with(|c: char| c.is_ascii_lowercase())
        {
            let Some((group, _)) = after.split_once(']') else {
                bail!("tools/recab/REQUIREMENTS.md:{number} §2 has the row `| {cell} |`, whose `[` is not closed");
            };
            for alternative in group.split('|') {
                let subcommand = command_words(alternative);
                ensure!(
                    !subcommand.is_empty(),
                    "tools/recab/REQUIREMENTS.md:{number} §2 has the row `| {cell} |`, whose optional \
                     subcommands cannot be read; write them as `[<sub> \\| <sub> N]`"
                );
                documented.commands.insert(format!("{command} {}", subcommand.join(" ")));
            }
        }
        documented.commands.insert(command);
    }
    Ok(documented)
}

/// The command words `text` starts with: it ends at the first flag bracket, value or string.
fn command_words(text: &str) -> Vec<&str> {
    text.split_whitespace()
        .take_while(|word| {
            !word.starts_with(|c: char| c == '[' || c == '"' || c.is_ascii_uppercase())
                && !word.contains(['<', '>'])
                && !word.contains("..")
        })
        .collect()
}

/// The environment-read call forms recab may not use outside the allowlist.
const ENV_READ_CALLS: &[&str] =
    &["env::var_os", "env::var", "env::vars_os", "env::vars", "var_os", "var", "vars_os", "vars"];

/// Every environment read in `tools/recab/src` that is not on [`RECAB_ENV_ALLOWLIST`], as
/// problems naming the file, line, function and variable.
fn recab_environment_reads(root: &Path) -> Result<Vec<String>> {
    let dir = root.join("tools/recab/src");
    let mut files = Vec::new();
    rust_files(&dir, &mut files)?;
    files.sort();
    let mut problems = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let relative = path.strip_prefix(root).unwrap_or(&path).display().to_string();
        let constants = string_constants(&text);
        let mut function = String::from("<outside a function>");
        for (index, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            if let Some(name) = function_named(line) {
                function = name;
            }
            for (call, variable) in environment_reads(line, &constants) {
                let allowed = RECAB_ENV_ALLOWLIST
                    .iter()
                    .any(|(file, allowed_function, allowed_variable)| {
                        *file == relative && *allowed_function == function && *allowed_variable == variable
                    });
                if !allowed {
                    problems.push(format!(
                        "{relative}:{} reads the environment variable {variable} in {function}() with {call}; \
                         recab may read only PATH (find_on_path), RECUPDATE_CACHE_DIR (fetch) \
                         and RECAB_LOCK_FD (inherited_lock). Take the value from an \
                         argument or a file instead, or add (file, function, variable) to RECAB_ENV_ALLOWLIST \
                         in xtask/src/tasks/check.rs, or \
                         set {RECAB_CONTRACT_SKIP}=1 with the reason.",
                        index + 1
                    ));
                }
            }
        }
    }
    Ok(problems)
}

/// The `fn` a line declares, if it declares one.
fn function_named(line: &str) -> Option<String> {
    let start = line.find("fn ")? + 3;
    let name: String = line[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// The environment reads of one line: (call form, variable or `<not a literal>`). A constant
/// argument is resolved through `constants`, as `env::var(LOCK_FD_ENV)`.
fn environment_reads(line: &str, constants: &std::collections::BTreeMap<String, String>) -> Vec<(String, String)> {
    let mut reads = Vec::new();
    for call in ENV_READ_CALLS {
        let needle = format!("{call}(");
        let mut at = 0;
        while let Some(found) = line[at..].find(&needle) {
            let start = at + found;
            let open = start + needle.len();
            at = open;
            // A bare form also occurs inside a qualified one (`env::var(` contains `var(`), and
            // inside an unrelated name; count only a real bare call, once, as the longer form.
            if !call.contains("::") {
                let before = line[..start].chars().next_back();
                if before.is_some_and(|c| c == ':' || c == '_' || c.is_ascii_alphanumeric()) {
                    continue;
                }
            }
            let argument: String = line[open..].chars().take_while(|c| *c != ')' && *c != ',').collect();
            let argument = argument.trim();
            let variable = if let Some(literal) = argument.strip_prefix('"') {
                literal.split('"').next().unwrap_or_default().to_owned()
            } else {
                constants.get(argument).cloned().unwrap_or_else(|| argument.to_owned())
            };
            reads.push((format!("std::{call}"), variable));
        }
    }
    reads
}

/// The `const NAME: &str = "value";` definitions of one file, for resolving an environment
/// variable named by a constant.
fn string_constants(text: &str) -> std::collections::BTreeMap<String, String> {
    let mut values = std::collections::BTreeMap::new();
    for line in text.lines() {
        let Some(at) = line.find("const ") else { continue };
        let rest = line[at + 6..].trim_start();
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let Some(equals) = line.find('=') else { continue };
        let Some(open) = line[equals..].find('"') else { continue };
        let after = &line[equals + open + 1..];
        let Some(close) = after.find('"') else { continue };
        values.insert(name, after[..close].to_owned());
    }
    values
}

/// Every `.rs` file under `dir`.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            rust_files(&path, out)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// The connections the system makes by itself (25, D12)

/// `cargo xtask check`'s privacy-host step: the release channel's host and both variants'
/// `home_url` host appear in the website's privacy page, which lists what the system
/// connects to by itself (docs/production-readiness-designs/25-docs-website-truth.md, D12).
fn privacy_hosts(root: &Path) -> Result<()> {
    let page = root.join("docs/website/src/components/pages/PrivacyPage.astro");
    let text = std::fs::read_to_string(&page)
        .with_context(|| format!("reading {}; run git submodule update --init docs/website", page.display()))?;
    let release = root.join("tools/recupdate/src/release.rs");
    let source = std::fs::read_to_string(&release).with_context(|| format!("reading {}", release.display()))?;
    let channel = url_in_function(&source, "fn channel_url(").context(
        "tools/recupdate/src/release.rs has no URL inside channel_url(); the privacy-host check reads the \
         channel the daily release check contacts there",
    )?;
    let mut hosts = vec![(host_of(&channel), "tools/recupdate/src/release.rs".to_owned(), channel)];
    for distro in distro_contract::distro_ids(root) {
        let path = root.join("distro/variants").join(&distro).join("distro.toml");
        let variant = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let url = toml_string(&variant, "home_url").with_context(|| {
            format!("{} has no home_url; the privacy page lists the page the desktop opens by itself", path.display())
        })?;
        // An empty home_url opens no page by itself, so there is nothing to disclose.
        if !url.trim().is_empty() {
            hosts.push((host_of(&url), path.display().to_string(), url));
        }
    }
    let mut problems = Vec::new();
    for (host, file, url) in hosts {
        if !text.contains(host.as_str()) {
            problems.push(format!(
                "the system now contacts {host} by itself ({file}: {url}); add it to the privacy page's \
                 connections table in docs/website/src/components/pages/PrivacyPage.astro, or set \
                 {PRIVACY_HOST_SKIP}=1 with the reason."
            ));
        }
    }
    ensure!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// The first URL literal in the body of the function `header` starts.
fn url_in_function(source: &str, header: &str) -> Option<String> {
    let lines: Vec<&str> = source.lines().collect();
    let start = lines.iter().position(|line| line.contains(header))?;
    for line in &lines[start + 1..] {
        if line.starts_with('}') {
            break;
        }
        let Some(at) = line.find("\"http") else { continue };
        let rest = &line[at + 1..];
        let end = rest[1..].find('"')?;
        return Some(rest[..=end].to_owned());
    }
    None
}

/// The host of a URL, without scheme, port or path.
fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    rest.split(['/', ':']).next().unwrap_or(rest).to_owned()
}

/// The string value of `key = "…"` in a TOML text, outside comments.
fn toml_string(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some(rest) = line.strip_prefix(key) else { continue };
        let Some(rest) = rest.trim_start().strip_prefix('=') else { continue };
        let Some(rest) = rest.trim().strip_prefix('"') else { continue };
        if let Some(end) = rest.find('"') {
            return Some(rest[..end].to_owned());
        }
    }
    None
}

/// The guest scripts: files under `distro/builder/guest/` with a `#!/bin/sh` shebang.
fn guest_scripts(root: &Path) -> Result<Vec<PathBuf>> {
    let mut scripts = Vec::new();
    // The builder's guest scripts, the scenarios' scripts and the hardware collector: all
    // run under bash on LevitateOS and busybox ash on AcornOS.
    let mut stack: Vec<PathBuf> = ["distro/builder/guest", "testing/install-tests/test-scripts", "testing/hardware"]
        .iter()
        .map(|dir| root.join(dir))
        .filter(|dir| dir.is_dir())
        .collect();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let text = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            let first = text.split(|&b| b == b'\n').next().unwrap_or_default();
            let shebang = String::from_utf8_lossy(first);
            if shebang.trim_end() == "#!/bin/sh" || shebang.starts_with("#!/bin/sh ") {
                scripts.push(path);
            }
        }
    }
    scripts.sort();
    Ok(scripts)
}

fn parse_all(shell: &str, args: &[&str], scripts: &[PathBuf]) -> Result<()> {
    let mut failures = Vec::new();
    let outputs = parallel::map(scripts, |path| Command::new(shell).args(args).arg(path).output());
    for (path, output) in scripts.iter().zip(outputs) {
        let output = output.with_context(|| format!("running {shell}"))?;
        if !output.status.success() {
            failures.push(format!("{}: {}", path.display(), String::from_utf8_lossy(&output.stderr).trim()));
        }
    }
    if !failures.is_empty() {
        bail!("{}", failures.join("\n"));
    }
    Ok(())
}

/// One SHA-256 over everything the scripts of `packages` read: [`JS_FOLDERS`] as they are on
/// disk without what git ignores, docs/content's generated index, [`JS_ROOT_FILES`], the
/// scripts' names, bun's version and the day.
fn js_files_digest(root: &Path, packages: &[PathBuf]) -> Result<String> {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    let mut add = |name: &str, content: &[u8]| {
        hash.update(format!("{name}\0{}\0", content.len()));
        hash.update(content);
    };
    for package in packages {
        ensure!(
            JS_FOLDERS.iter().any(|folder| package.starts_with(root.join(folder))),
            "{} is in none of the folders this reads",
            package.display()
        );
    }
    add("scripts", PACKAGE_SCRIPTS.join(" ").as_bytes());
    // docs/website's check:truth compares dates with today's.
    let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs() / 86_400;
    add("day", day.to_string().as_bytes());
    add("bun", &Command::new("bun").arg("--version").output().context("running bun")?.stdout);
    let mut files: Vec<PathBuf> = JS_ROOT_FILES.iter().map(PathBuf::from).collect();
    for folder in JS_FOLDERS {
        let listed = Command::new("git")
            .arg("-C")
            .arg(root.join(folder))
            .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
            .output()
            .context("running git")?;
        ensure!(listed.status.success(), "listing the files of {folder} failed");
        let names = String::from_utf8(listed.stdout).context("a file name is not UTF-8")?;
        files.extend(names.split('\0').filter(|name| !name.is_empty()).map(|name| Path::new(folder).join(name)));
    }
    let generated = Path::new("docs/content/src/generated");
    for entry in std::fs::read_dir(root.join(generated)).context("reading docs/content's generated index")? {
        files.push(generated.join(entry?.file_name()));
    }
    files.sort();
    files.dedup();
    for file in files {
        let path = root.join(&file);
        let name = file.display().to_string();
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_symlink() => {
                add(&format!("{name} link"), std::fs::read_link(&path)?.as_os_str().as_encoded_bytes());
            }
            Ok(_) => add(&name, &std::fs::read(&path).with_context(|| format!("reading {name}"))?),
            // Removed, not yet committed.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => add(&format!("{name} removed"), &[]),
            Err(e) => return Err(e).with_context(|| format!("reading {name}")),
        }
    }
    Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

/// The JavaScript workspace's packages: the root `package.json` `workspaces`.
pub fn workspace_packages(root: &Path) -> Result<Vec<PathBuf>> {
    let manifest = root.join("package.json");
    let json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&manifest).with_context(|| format!("reading {}", manifest.display()))?,
    )
    .with_context(|| format!("parsing {}", manifest.display()))?;
    let members = json["workspaces"]
        .as_array()
        .ok_or_else(|| anyhow!("{} has no workspaces list", manifest.display()))?;
    members
        .iter()
        .map(|member| {
            let member = member
                .as_str()
                .ok_or_else(|| anyhow!("{}: a workspaces entry is not a string", manifest.display()))?;
            Ok(root.join(member))
        })
        .collect()
}

pub(crate) fn package_scripts(dir: &Path) -> Result<Vec<String>> {
    let manifest = dir.join("package.json");
    let json: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&manifest).with_context(|| format!("reading {}", manifest.display()))?,
    )
    .with_context(|| format!("parsing {}", manifest.display()))?;
    Ok(json["scripts"]
        .as_object()
        .map(|scripts| scripts.keys().cloned().collect())
        .unwrap_or_default())
}

static JS_WORKSPACE_INSTALLED: AtomicBool = AtomicBool::new(false);

/// Installs the one JavaScript workspace (root `package.json`, root `bun.lock`), once
/// per xtask run: every later caller (gen, check tui, inspect) reuses that install.
pub fn install_js_workspace(root: &Path) -> Result<()> {
    if JS_WORKSPACE_INSTALLED.load(Ordering::Relaxed) {
        return Ok(());
    }
    command(root, "bun", &["install", "--frozen-lockfile"])?;
    JS_WORKSPACE_INSTALLED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Runs a command in `dir`; on failure, the error carries the tail of its output.
pub fn command(dir: &Path, program: &str, args: &[&str]) -> Result<()> {
    let output = Command::new(program)
        .current_dir(dir)
        .args(args)
        .output()
        .with_context(|| format!("running {program}"))?;
    if !output.status.success() {
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        let tail: Vec<&str> = text.lines().rev().take(20).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        bail!("{program} {} failed:\n{}", args.join(" "), tail.join("\n"));
    }
    Ok(())
}
