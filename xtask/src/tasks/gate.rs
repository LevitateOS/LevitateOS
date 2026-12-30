//! `gate`: the local gate (docs/production-readiness-designs/21-testing-and-ci.md, parts 2
//! and 4). `gate run` builds the products and runs the scenario matrix of `testing/gate.toml`
//! for each distro and writes one report under `~/.local/state/levitate-gate/reports/`;
//! `release publish` publishes only a release folder a clean release-level report built and
//! passed (`publish_check`). The gate never commits and never polls: it runs to the end.

use crate::util::turn;
use anyhow::{Context, Result, bail, ensure};
use distro_contract::profile::Flavour;
use distro_contract::runs::{self, InstallDriver, RunStatus};
use distro_contract::{ProductId, ScenarioId};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

pub const USAGE: &str = "usage:
  cargo xtask gate run [--level nightly|release|published] [--kind full|relock] [--max-hours N]
        [--allow-dirty] [--force-kind REASON] [--without ID REASON] [--scheduled] [DISTRO]...
  cargo xtask gate status
  cargo xtask gate check DISTRO [--dir DIR]
  cargo xtask gate record --report ID
  cargo xtask gate record-hardware OS VERSION MACHINE CHECKLIST COLLECTOR [--relock]
  cargo xtask gate timer install|remove

run does, in order: git facts (a dirty tree is refused unless --allow-dirty, which the report
records), for the distros that get products what `cargo xtask build` refuses (so that it stops
the run now, and a later push does not stop it), quick checks (cargo xtask
check, cargo xtask check tui, cargo deny check licenses advisories, recmcp's MCP conformance
tests), for a level with recipe_e2e Recipe e2e
(tools/recipe with --features test-hooks; needs RECIPE_GINUX,
RECIPE_IMAGE and RECIPE_IMAGE_LAYOUT from `recipe runtime stage`; the timers read them from
~/.config/levitate-gate/env), then for each distro
(default: all) the level's products (cargo xtask build) and its cells (cargo xtask test): the
cells testing/gate.toml marks `early`, then the others, each in file order. Products and cells
run without the RECIPE_* and GINUX_* variables of the Recipe e2e step, so a product gets the
same key as in a build by hand. A failed step does not stop the others.
A product is not built again when its newest successful run was built by a gate run of this
checkout, in a clean tree, from HEAD or from an ancestor that differs from HEAD only in test
code or the website (testing/install-tests, testing/gate.toml, docs/website, xtask/src/tasks/gate.rs, xtask/src/tasks/tui/),
and its files are still the ones that run recorded; the report names the commit it was built
from. What `cargo xtask build` refuses is refused for it too. A cell
whose newest finished run with the same mode, flavour and driver passed for the same inputs is
`cached`; cargo xtask reset DISTRO forgets those results.
--max-hours N starts no new product or cell after N hours; what is left is not-run and the
report is not a pass.
--kind relock is taken only when nothing changed in the kernel, the installer apps or the
desktop inputs since the commit the published channel's `verification` names; otherwise the
run is full and says why (--force-kind REASON keeps relock, recorded in the report).
--scheduled (the timers) runs only in the gate worktree ~/Projects/LevitateOS-gate: with the
gate lock held it fetches, checks out origin's default branch detached and updates the
submodules, then runs the gate of that commit; the gate it starts takes that lock through the
descriptor it is passed (LEVITATE_GATE_LOCK_FD), never by taking it again, and a descriptor
that is not this machine's gate lock file is refused. It skips a night whose commit equals the
last report's and runs first the distro the time limit cut last time. A report whose worktree
changed during the run (HEAD or `git status`) is failed. The report: report.json and report.md in
~/.local/state/levitate-gate/reports/<UTC time>-<commit>/, logs beside them; the newest 14 are
kept, and any a ledger entry (testing/verification/gate/) names.

status prints the newest report: its commit, what did not pass with its evidence and log, and
the command that reruns it.
check is release publish's gate step without publishing. The report is the newest release-level
report that ran DISTRO (with --dir, the one whose release product built that ISO); it must be
finished, not cut for DISTRO, from a clean tree whose commit is release.json's source.commit
(or, for a reused release product, a later commit that differs from it only in test code,
worked out again from git), with every step passed (the gate's own recorded skips aside),
every product of DISTRO passed, and exactly the release level's cells of DISTRO, each pass or
cached. Then the hardware records its kind needs (testing/hardware/machines.toml,
testing/verification/hardware/<os>-<version>/<machine>.md). It refuses while a gate run holds
the lock.
record copies a report's summary per distro into testing/verification/gate/<os>-<version>.json.
record-hardware checks that every line of a filled testing/hardware/checklist.md has a result
([pass], [fail] or [n/a]) and copies it, and the report of testing/hardware/collect.sh, into
testing/verification/hardware/<os>-<version>/; --relock needs only the \"Boot and login\" lines.
timer install writes and starts the systemd user timers (nightly 01:00, release level Saturday
22:00) that run the gate in the detached worktree ~/Projects/LevitateOS-gate (created from
origin's default branch when absent), and writes ~/.config/levitate-gate/env (the Recipe e2e
variables, from this shell) when it is missing; timer remove stops and deletes them (the
worktree and the env file stay).";

/// The matrix, relative to the repo root.
const MATRIX: &str = "testing/gate.toml";
/// The machines a release is checked on.
const MACHINES: &str = "testing/hardware/machines.toml";
/// The hardware checklist template.
const CHECKLIST: &str = "testing/hardware/checklist.md";
/// The committed ledger of what was proven.
const LEDGER: &str = "testing/verification";
/// Reports kept besides those a ledger entry names.
const KEEP_REPORTS: usize = 14;
/// The section of the checklist a relock release needs.
const RELOCK_SECTION: &str = "Boot and login";
/// The worktree the timers run in, under $HOME.
const GATE_WORKTREE: &str = "Projects/LevitateOS-gate";
/// The systemd user units, by level: (unit name, OnCalendar, extra arguments).
const TIMERS: &[(&str, &str, &str)] = &[
    (
        "levitate-gate",
        "*-*-* 01:00",
        "--level nightly --max-hours 7",
    ),
    (
        "levitate-gate-release",
        "Sat *-*-* 22:00",
        "--level release",
    ),
];
/// The timers' environment file, under $HOME: the Recipe e2e variables.
const ENV_FILE: &str = ".config/levitate-gate/env";
/// The variables Recipe's e2e step needs, and the ones it uses when set.
const RECIPE_ENV: &[&str] = &["RECIPE_GINUX", "RECIPE_IMAGE", "RECIPE_IMAGE_LAYOUT"];
const RECIPE_ENV_OPTIONAL: &[&str] = &["RECIPE_GINUX_STATE_ROOT", "RECIPE_GINUX_RUN_ROOT"];
/// Steps the gate itself records as skipped (parts of topic 21 not built yet). Any other
/// skipped or failed step stops a publish.
const ALLOWED_SKIPS: &[&str] = &["host checks", "desktop-apps stories"];
/// What may differ between the commit a product was built from and the commit a gate run checks
/// with that product: nothing here reaches a product. The builder's inputs are the part keys of
/// distro/builder/src/parts.rs (`system_inputs`, `overlay_inputs`), and none of them covers
/// these paths: the folders and root files of `system_sources_digest`, and the crates the
/// builder and the shipped tools compile from, which do not include install-tests or xtask.
/// `xtask/src/tasks/gate.rs` does choose how a product is built, so a product is reused only
/// when [`build_rule`] is the one it was built by. A path that ends in `/` is a folder; any
/// other must match whole, so a submodule counts only as its pointer. Add a path only with the
/// same proof.
const TEST_ONLY: &[&str] = &[
    // The release notes there get the tests a release passed, after it is built.
    "docs/website",
    "testing/install-tests",
    "testing/gate.toml",
    "tools/recshuttle",
    "xtask/src/tasks/gate.rs",
    "xtask/src/tasks/tui/",
];
/// The variables of the Recipe e2e step start with these ([`RECIPE_ENV`] and the others
/// `recipe runtime stage` prints). Products and cells start without them: the builder puts the
/// text of RECIPE_IMAGE and RECIPE_MINIMAL_IMAGE into a part's key, and without them it takes
/// the images `tools/recipe/bootstrap/` pins.
const E2E_ENV_PREFIXES: &[&str] = &["RECIPE_", "GINUX_"];
/// Not removed: how long a Recipe run of the builder may be silent. It changes no key.
const E2E_ENV_KEPT: &str = "RECIPE_OUTPUT_TIMEOUT_SECS";
/// Set by a `--scheduled` run for the gate it starts after updating the worktree: that
/// parent holds the lock, and passes it as descriptor [`PASSED_LOCK_FD`]; this variable names
/// the number. The variable alone is no evidence (see [`inherited_lock`]).
const LOCK_FD_ENV: &str = "LEVITATE_GATE_LOCK_FD";
/// The descriptor number a `--scheduled` run passes the gate lock on as.
const PASSED_LOCK_FD: libc::c_int = 9;

/// Report statuses that count as passed.
const PASSED: &[&str] = &["pass", "cached"];

pub fn run(args: &[String]) -> Result<()> {
    let Some((sub, rest)) = args.split_first() else {
        bail!("{USAGE}");
    };
    match sub.as_str() {
        "run" => gate_run(rest),
        "status" => {
            ensure!(rest.is_empty(), "{USAGE}");
            status()
        }
        "check" => {
            let (positional, options) = parse(rest, &["--dir"], &[])?;
            ensure!(positional.len() == 1, "{USAGE}");
            let root = crate::util::repo::repo_root()?;
            let dir = options.get("--dir").map(PathBuf::from);
            let (dir, verification, _) = publish_check(&root, &positional[0], dir.as_deref(), None)?;
            println!(
                "{} may be published: {} (report {})",
                positional[0],
                dir.map(|d| d.display().to_string()).unwrap_or_default(),
                verification["report"].as_str().unwrap_or_default()
            );
            Ok(())
        }
        "record" => {
            let (positional, options) = parse(rest, &["--report"], &[])?;
            ensure!(positional.is_empty(), "{USAGE}");
            let id = options
                .get("--report")
                .context("record needs --report ID (a folder name under the reports)")?;
            record(id)
        }
        "record-hardware" => {
            let (positional, options) = parse(rest, &[], &["--relock"])?;
            ensure!(positional.len() == 5, "{USAGE}");
            record_hardware(&positional, options.contains_key("--relock"))
        }
        "timer" => match rest {
            [what] if what == "install" => timer_install(),
            [what] if what == "remove" => timer_remove(),
            _ => bail!("{USAGE}"),
        },
        "--help" | "-h" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => bail!("unknown gate command '{other}'\n{USAGE}"),
    }
}

/// `positional` and `--option value` / `--flag` (value "") from `args`.
fn parse(
    args: &[String],
    valued: &[&str],
    flags: &[&str],
) -> Result<(Vec<String>, BTreeMap<String, String>)> {
    let mut positional = Vec::new();
    let mut options = BTreeMap::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if valued.contains(&arg.as_str()) {
            let value = iter
                .next()
                .with_context(|| format!("{arg} needs a value\n{USAGE}"))?;
            options.insert(arg.clone(), value.clone());
        } else if flags.contains(&arg.as_str()) {
            options.insert(arg.clone(), String::new());
        } else if arg.starts_with("--") {
            bail!("unknown option {arg}\n{USAGE}");
        } else {
            positional.push(arg.clone());
        }
    }
    Ok((positional, options))
}

// ---------------------------------------------------------------------------------------
// The matrix

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MatrixFile {
    levels: BTreeMap<String, LevelFile>,
    recipe: RecipeStep,
    hardware: HardwareRule,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ProductFile {
    Name(String),
    Scoped {
        name: String,
        #[serde(default)]
        distro: Option<Vec<String>>,
    },
}

impl ProductFile {
    fn name(&self) -> &str {
        match self {
            Self::Name(name) => name,
            Self::Scoped { name, .. } => name,
        }
    }

    fn distros(&self) -> Option<&[String]> {
        match self {
            Self::Name(_) => None,
            Self::Scoped { distro, .. } => distro.as_deref(),
        }
    }
}

#[derive(Clone)]
struct WantedProduct {
    id: ProductId,
    distros: Option<Vec<String>>,
}

impl WantedProduct {
    fn runs_on(&self, distro: &str) -> bool {
        self.distros
            .as_ref()
            .is_none_or(|ds| ds.iter().any(|d| d == distro))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LevelFile {
    extends: Option<String>,
    /// Whether the level runs Recipe's e2e suites (step 4); a level that extends one that does, does too.
    #[serde(default)]
    recipe_e2e: bool,
    #[serde(default)]
    products: Vec<ProductFile>,
    #[serde(default)]
    cells: Vec<toml::Spanned<CellFile>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CellFile {
    scenario: String,
    mode: Option<String>,
    flavour: Option<String>,
    driver: Option<String>,
    distro: Option<Vec<String>>,
    /// Run before every cell without the mark. Missing in matrices older than the mark.
    #[serde(default)]
    early: bool,
}

/// Step 4: what the Recipe e2e run builds and runs.
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RecipeStep {
    features: Vec<String>,
    tests: Vec<String>,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct HardwareRule {
    full: String,
    relock: String,
}

/// One cell, checked.
#[derive(Clone)]
struct Cell {
    line: usize,
    scenario: ScenarioId,
    mode: recpart::InstallMode,
    flavour: Flavour,
    driver: InstallDriver,
    distros: Option<Vec<String>>,
    early: bool,
}

impl Cell {
    fn runs_on(&self, distro: &str) -> bool {
        self.distros
            .as_ref()
            .is_none_or(|d| d.iter().any(|x| x == distro))
    }

    fn label(&self) -> String {
        let mut label = format!("{} ({}, {}", self.scenario.key(), self.mode, self.flavour);
        if self.scenario == ScenarioId::Install {
            label.push_str(&format!(", driver {}", self.driver));
        }
        label.push(')');
        label
    }

    /// The command that runs this cell alone.
    fn command(&self, distro: &str) -> String {
        let mut command = format!(
            "cargo xtask test {} {distro} --mode {} --flavour {}",
            self.scenario.key(),
            self.mode,
            self.flavour
        );
        if self.driver == InstallDriver::Ui {
            command.push_str(" --driver ui");
        }
        command
    }
}

/// One level, with the levels it extends folded in, its cells in the order they run.
struct Level {
    name: String,
    recipe_e2e: bool,
    products: Vec<WantedProduct>,
    cells: Vec<Cell>,
}

impl Level {
    /// The products this level builds for one distro, in build order.
    fn products_for(&self, distro: &str) -> Vec<ProductId> {
        self.products
            .iter()
            .filter(|p| p.runs_on(distro))
            .map(|p| p.id)
            .collect()
    }
}

struct Matrix {
    levels: Vec<Level>,
    recipe: RecipeStep,
}

impl Matrix {
    fn level(&self, name: &str) -> Result<&Level> {
        self.levels
            .iter()
            .find(|l| l.name == name)
            .with_context(|| {
                let names: Vec<&str> = self.levels.iter().map(|l| l.name.as_str()).collect();
                format!(
                    "{MATRIX} has no level '{name}'; its levels are {}",
                    names.join(", ")
                )
            })
    }
}

fn line_of(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())].matches('\n').count() + 1
}

fn scenario_named(name: &str) -> Option<ScenarioId> {
    ScenarioId::ALL.into_iter().find(|s| s.key() == name)
}

fn load_matrix(root: &Path) -> Result<Matrix> {
    let path = root.join(MATRIX);
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    parse_matrix(root, &text)
}

/// Whether `text` is a full object name, which git takes as nothing else.
fn is_commit(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The matrix as the report's `commit` had it: what that run actually built and ran. Reading
/// the publishing checkout's copy would compare a report with a matrix it never saw.
fn load_matrix_at(root: &Path, commit: &str) -> Result<Matrix> {
    // The report names a full object name; anything else (`-x`, a branch, `?`) is not a commit
    // this function can safely hand to git.
    ensure!(
        is_commit(commit),
        "the report names '{commit}' as its commit, which is not a 40-character lowercase hex object name; a gate \
         report carries the full commit"
    );
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", "--end-of-options", &format!("{commit}:{MATRIX}")])
        .stderr(Stdio::piped())
        .output()
        .with_context(|| format!("running git show {commit}:{MATRIX}"))?;
    ensure!(
        output.status.success(),
        "reading {MATRIX} at the report's commit {commit} failed: {}; if this checkout does not have that commit, \
         run git fetch",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let text = String::from_utf8_lossy(&output.stdout);
    parse_matrix(root, &text)
}

fn parse_matrix(root: &Path, text: &str) -> Result<Matrix> {
    let file: MatrixFile = toml::from_str(text).with_context(|| format!("parsing {MATRIX}"))?;
    let distros = distro_contract::distro_ids(root);
    ensure!(
        file.hardware.full == "required",
        "{MATRIX} [hardware] full = \"{}\": the gate knows \"required\" (every machine {MACHINES} marks required)",
        file.hardware.full
    );
    ensure!(
        file.hardware.relock == "one",
        "{MATRIX} [hardware] relock = \"{}\": the gate knows \"one\" (one required machine)",
        file.hardware.relock
    );
    ensure!(
        !file.recipe.tests.is_empty(),
        "{MATRIX} [recipe] tests is empty; name the e2e test targets"
    );

    let mut levels = Vec::new();
    for name in file.levels.keys() {
        // The chain of levels this one extends, oldest first.
        let mut chain = vec![name.clone()];
        let mut current = name;
        while let Some(parent) = &file.levels[current].extends {
            ensure!(
                file.levels.contains_key(parent),
                "{MATRIX}: level '{current}' extends '{parent}', which is not a level"
            );
            ensure!(
                !chain.contains(parent),
                "{MATRIX}: level '{name}' extends itself through '{parent}'"
            );
            chain.push(parent.clone());
            current = parent;
        }
        chain.reverse();
        let mut products = Vec::new();
        let mut cells = Vec::new();
        for level in &chain {
            let level_file = &file.levels[level];
            for product in &level_file.products {
                let name = product.name();
                let id = ProductId::from_name(name).with_context(|| {
                    format!("{MATRIX}: level '{level}' names product '{name}', which is not a product")
                })?;
                let scope = product.distros();
                if let Some(ds) = scope {
                    for d in ds {
                        ensure!(
                            distros.contains(d),
                            "{MATRIX}: level '{level}' limits product '{name}' to unknown distro '{d}'"
                        );
                    }
                }
                if id == ProductId::Container {
                    ensure!(
                        scope.is_some_and(|ds| !ds.is_empty() && ds.iter().all(|d| d == "acorn")),
                        "{MATRIX}: the container product is built only for acorn; write it as \
                         {{ name = \"container\", distro = [\"acorn\"] }}"
                    );
                }
                let wanted = WantedProduct {
                    id,
                    distros: scope.map(|ds| ds.to_vec()),
                };
                let same = |p: &WantedProduct| {
                    p.id == id && p.distros == wanted.distros
                };
                if !products.iter().any(same) {
                    products.push(wanted);
                }
            }
            for spanned in &level_file.cells {
                let line = line_of(text, spanned.span().start);
                let cell = spanned.get_ref();
                let at = |what: String| format!("{MATRIX} line {line}: {what}");
                let scenario = scenario_named(&cell.scenario).with_context(|| {
                    at(format!(
                        "'{}' is not a scenario (cargo xtask test --help lists them)",
                        cell.scenario
                    ))
                })?;
                let mode = match &cell.mode {
                    None => recpart::InstallMode::Ab,
                    Some(m) => <recpart::InstallMode as clap::ValueEnum>::from_str(m, false)
                        .map_err(|_| {
                            anyhow::anyhow!(at(format!("mode '{m}' is not ab or mutable")))
                        })?,
                };
                let flavour = match &cell.flavour {
                    None => Flavour::Base,
                    Some(f) => f.parse::<Flavour>().map_err(|_| {
                        anyhow::anyhow!(at(format!("flavour '{f}' is not base or desktop")))
                    })?,
                };
                let driver = match &cell.driver {
                    None => InstallDriver::Tools,
                    Some(d) => InstallDriver::from_name(d)
                        .with_context(|| at(format!("driver '{d}' is not tools or ui")))?,
                };
                ensure!(
                    cell.driver.is_none() || scenario == ScenarioId::Install,
                    "{}",
                    at(format!(
                        "driver is a setting of install; {} takes the install run above it",
                        scenario.key()
                    ))
                );
                if let Some(names) = &cell.distro {
                    for d in names {
                        ensure!(
                            distros.contains(d),
                            "{}",
                            at(format!("distro '{d}' is not one of {}", distros.join(", ")))
                        );
                    }
                }
                let cell_distros: Vec<String> = cell
                    .distro
                    .clone()
                    .unwrap_or_else(|| distros.clone());
                if let Some(product) = scenario.input_for(flavour).iso {
                    for d in &cell_distros {
                        ensure!(
                            products.iter().any(|p| p.id == product && p.runs_on(d)),
                            "{}",
                            at(format!(
                                "{} needs the {} product for {d}; add it to the products of level '{level}' or a level it extends",
                                scenario.key(),
                                product.name()
                            ))
                        );
                    }
                }
                if scenario.needs_container_product() {
                    for d in &cell_distros {
                        ensure!(
                            products
                                .iter()
                                .any(|p| p.id == ProductId::Container && p.runs_on(d)),
                            "{}",
                            at(format!(
                                "{} needs the container product for {d}; add it to the products of level '{level}' or a level it extends",
                                scenario.key()
                            ))
                        );
                    }
                }
                cells.push(Cell {
                    line,
                    scenario,
                    mode,
                    flavour,
                    driver,
                    distros: cell.distro.clone(),
                    early: cell.early,
                });
            }
        }
        // The early cells first; both groups keep the file's order.
        cells.sort_by_key(|cell| !cell.early);
        levels.push(Level {
            name: name.clone(),
            recipe_e2e: chain.iter().any(|level| file.levels[level].recipe_e2e),
            products,
            cells,
        });
    }
    Ok(Matrix {
        levels,
        recipe: file.recipe,
    })
}

/// The producer an installed-system cell needs: an install cell with its mode, flavour and
/// (for `needs_ui_driver`) driver, on every distro the consumer runs on.
fn produces(producer: &Cell, consumer: &Cell, distros: &[String]) -> bool {
    producer.scenario == ScenarioId::Install
        && producer.mode == consumer.mode
        && producer.flavour == consumer.flavour
        && (!consumer.scenario.needs_ui_driver() || producer.driver == InstallDriver::Ui)
        && distros
            .iter()
            .filter(|d| consumer.runs_on(d))
            .all(|d| producer.runs_on(d))
}

/// `cargo xtask check`'s step: the matrix parses, every consumer follows its producer, and no
/// cell needs an `--install-run`, which the gate never passes.
pub fn check_matrix(root: &Path) -> Result<()> {
    let matrix = load_matrix(root)?;
    let distros = distro_contract::distro_ids(root);
    let mut problems = Vec::new();
    for level in &matrix.levels {
        for (index, cell) in level.cells.iter().enumerate() {
            if cell.scenario.needs_published_1_0_run() {
                problems.push(format!(
                    "level {}: {} on line {} boots an install of the published 1.0 that only --install-run names, and \
                     the gate passes none, so the cell can never pass; take it out, or make the scenario install the \
                     published 1.0 itself, as {} does",
                    level.name,
                    cell.label(),
                    cell.line,
                    ScenarioId::MachineState10.key()
                ));
                continue;
            }
            if !cell.scenario.input().install_run {
                continue;
            }
            if level.cells[..index]
                .iter()
                .any(|p| produces(p, cell, &distros))
            {
                continue;
            }
            let need = format!(
                "an install cell with mode {}, flavour {}{}",
                cell.mode,
                cell.flavour,
                if cell.scenario.needs_ui_driver() {
                    ", driver ui"
                } else {
                    ""
                }
            );
            match level.cells[index + 1..].iter().find(|p| produces(p, cell, &distros)) {
                Some(later) if cell.early && !later.early => problems.push(format!(
                    "level {}: {} on line {} is marked early and runs before its producer, install on line {}, which is \
                     not; mark line {} early too, or take the mark off line {}",
                    level.name,
                    cell.label(),
                    cell.line,
                    later.line,
                    later.line,
                    cell.line
                )),
                Some(later) => problems.push(format!(
                    "level {}: {} on line {} comes before its producer, install on line {}; move line {} above line {}",
                    level.name,
                    cell.label(),
                    cell.line,
                    later.line,
                    later.line,
                    cell.line
                )),
                None => problems.push(format!(
                    "level {}: {} on line {} has no producer; add {need} above line {}",
                    level.name,
                    cell.label(),
                    cell.line,
                    cell.line
                )),
            }
        }
    }
    ensure!(
        problems.is_empty(),
        "{MATRIX}:\n  {}",
        problems.join("\n  ")
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Where the gate keeps its state

fn state_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir).join("levitate-gate"));
    }
    let home = std::env::var_os("HOME")
        .context("HOME is not set; the gate keeps its reports under ~/.local/state")?;
    Ok(PathBuf::from(home).join(".local/state/levitate-gate"))
}

fn reports_dir() -> Result<PathBuf> {
    Ok(state_dir()?.join("reports"))
}

fn last_path() -> Result<PathBuf> {
    Ok(state_dir()?.join("last.json"))
}

/// The report folders, newest first.
fn report_ids() -> Result<Vec<String>> {
    let dir = reports_dir()?;
    let mut ids: Vec<String> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| e.path().join("report.json").is_file())
            .filter_map(|e| e.file_name().to_str().map(str::to_owned))
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    ids.sort();
    ids.reverse();
    Ok(ids)
}

fn read_report(id: &str) -> Result<Value> {
    let path = reports_dir()?.join(id).join("report.json");
    let bytes = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("{} is not JSON", path.display()))
}

/// `cargo xtask check`'s note when the newest gate run failed or was cut short.
pub fn last_note() -> Option<String> {
    let bytes = fs::read(last_path().ok()?).ok()?;
    let last: Value = serde_json::from_slice(&bytes).ok()?;
    if last["passed"].as_bool() != Some(false) {
        return None;
    }
    let commit = last["commit"].as_str().unwrap_or("?");
    let short = &commit[..commit.len().min(12)];
    let level = last["level"].as_str().unwrap_or("?");
    let failed = last["failed"].as_u64().unwrap_or(0);
    let what = if last["cut"].as_str().is_some() {
        "was cut short by its time limit"
    } else {
        "failed"
    };
    Some(format!(
        "the {level} gate {what} on {short} ({failed} not passed); see cargo xtask gate status"
    ))
}

// ---------------------------------------------------------------------------------------
// gate run

/// A report being written: saved after every step, so a stopped run leaves what it did.
struct Report {
    dir: PathBuf,
    value: Value,
    /// The worktree, and its HEAD and `git status` when the run started: `finish` fails the
    /// report when either changed under it.
    root: PathBuf,
    head: String,
    status: String,
}

impl Report {
    fn save(&self) -> Result<()> {
        let path = self.dir.join("report.json");
        fs::write(&path, serde_json::to_vec_pretty(&self.value)?)
            .with_context(|| format!("writing {}", path.display()))
    }

    fn push(&mut self, list: &str, entry: Value) -> Result<()> {
        self.value[list]
            .as_array_mut()
            .expect("report lists are arrays")
            .push(entry);
        self.save()
    }

    fn logs(&self) -> PathBuf {
        self.dir.join("logs")
    }
}

/// The lock every gate run holds, so a second one is refused (dropped: released).
struct Lock(fs::File);

impl Lock {
    /// The descriptor of the held lock, to pass to the run that replaces this one.
    fn descriptor(&self) -> std::os::fd::RawFd {
        use std::os::fd::AsRawFd;
        self.0.as_raw_fd()
    }
}

/// The gate's lock file: `$XDG_RUNTIME_DIR/levitate-gate.lock`, else in the temporary
/// directory.
fn lock_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("levitate-gate.lock")
}

/// The gate lock: exclusive for a run, shared for a reader (publish) that must not read a
/// report while a run writes one. Refused, never waited for, when held the other way.
fn lock(exclusive: bool) -> Result<Lock> {
    use std::os::fd::AsRawFd;
    let path = lock_path();
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    // SAFETY: flock on a descriptor this function owns.
    let mode = if exclusive {
        libc::LOCK_EX
    } else {
        libc::LOCK_SH
    };
    let held = unsafe { libc::flock(file.as_raw_fd(), mode | libc::LOCK_NB) } != 0;
    ensure!(
        !held,
        "a gate run holds {}; wait for it to end (journalctl --user -u levitate-gate shows a timer's run)",
        path.display()
    );
    Ok(Lock(file))
}

/// The evidence a `--updated` run needs in place of taking the lock: the descriptor
/// [`LOCK_FD_ENV`] names is this machine's gate lock file (same device and inode) and holds
/// the lock. A variable that only says "the parent holds it" would let any process run a
/// second gate over the same reports. This is the descriptor rule of
/// docs/production-readiness-designs/14-ab-rollback-robustness.md, section 4, applied to this
/// tool's lock: recab applies it to `/run/lock/recab.lock`, the gate to its own
/// `levitate-gate.lock`.
fn inherited_lock() -> Result<()> {
    use std::os::fd::RawFd;
    use std::os::unix::fs::MetadataExt;
    let path = lock_path();
    let value = std::env::var(LOCK_FD_ENV).with_context(|| {
        format!(
            "--updated runs the gate a --scheduled run started, and must not take the lock it holds; it needs \
             {LOCK_FD_ENV} naming the descriptor that run passed. Run `cargo xtask gate run` without --updated here."
        )
    })?;
    let fd: RawFd = value.trim().parse().with_context(|| {
        format!("{LOCK_FD_ENV}='{value}' is not a descriptor number; the --scheduled run that holds the lock sets it")
    })?;
    let mut stat: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: fstat writes only into `stat`.
    ensure!(
        unsafe { libc::fstat(fd, &mut stat) } == 0,
        "the descriptor {fd} named by {LOCK_FD_ENV} is not open ({}): the run that passed it has ended; run \
         `cargo xtask gate run` without --updated here",
        std::io::Error::last_os_error()
    );
    let file = fs::metadata(&path).with_context(|| format!("reading {}", path.display()))?;
    ensure!(
        (stat.st_mode & libc::S_IFMT) == libc::S_IFREG
            && stat.st_dev == file.dev()
            && stat.st_ino == file.ino(),
        "the descriptor {fd} named by {LOCK_FD_ENV} is not this machine's gate lock {} (the descriptor is \
         device {} inode {}, the file device {} inode {}): another process may be holding the gate; run \
         `cargo xtask gate run` without --updated here, or wait for that run to end",
        path.display(),
        stat.st_dev,
        stat.st_ino,
        file.dev(),
        file.ino()
    );
    // SAFETY: flock on a descriptor checked to be open.
    ensure!(
        unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) } == 0,
        "the descriptor {fd} named by {LOCK_FD_ENV} is the gate lock but does not hold it, so this run would \
         share the reports with another; run `cargo xtask gate run` without --updated here"
    );
    // The child's own children (quick checks, builds, scenarios) must not inherit it.
    // SAFETY: fcntl on a descriptor checked to be open.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
    ensure!(
        flags >= 0 && unsafe { libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) } >= 0,
        "cannot keep the inherited gate lock descriptor {fd} out of this run's children ({}); run `cargo xtask \
         gate run` without --updated here",
        std::io::Error::last_os_error()
    );
    Ok(())
}

fn utc_now() -> String {
    utc(SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0))
}

/// `YYYY-MM-DDTHH:MM:SSZ` of seconds since 1970.
pub(crate) fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stderr(Stdio::piped())
        .output()
        .with_context(|| format!("running git {}", args.join(" ")))?;
    ensure!(
        output.status.success(),
        "git {} in {} failed: {}",
        args.join(" "),
        dir.display(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Run `command` with its output into `log`; Ok when it exits 0.
fn logged(mut command: Command, log: &Path) -> Result<()> {
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    let out = fs::File::create(log).with_context(|| format!("creating {}", log.display()))?;
    let err = out.try_clone()?;
    let shown = format!("{command:?}");
    let status = command
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .status()
        .with_context(|| format!("starting {shown}"))?;
    ensure!(
        status.success(),
        "{shown} failed ({status}); log: {}",
        log.display()
    );
    Ok(())
}

/// Like [`logged`], appending the output to an existing log file.
fn logged_append(mut command: Command, log: &Path) -> Result<()> {
    if let Some(parent) = log.parent() {
        fs::create_dir_all(parent)?;
    }
    let out = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .with_context(|| format!("opening {}", log.display()))?;
    let err = out.try_clone()?;
    let shown = format!("{command:?}");
    let status = command
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .status()
        .with_context(|| format!("starting {shown}"))?;
    ensure!(
        status.success(),
        "{shown} failed ({status}); log: {}",
        log.display()
    );
    Ok(())
}

fn xtask(root: &Path) -> Result<Command> {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new(crate::util::repo::own_program());
    // Listed under the name this run was started with, not the `/proc` path.
    if let Some(name) = std::env::args_os().next() {
        command.arg0(name);
    }
    command.current_dir(root);
    Ok(command)
}

/// [`xtask`] without the variables of the Recipe e2e step, for products and cells. A cell builds
/// too (busybox-reproducible runs the builder's busybox recipe), and neither the part key nor a
/// cell's fingerprint says which environment it ran in, so both run as they do by hand.
fn xtask_without_e2e_env(root: &Path) -> Result<Command> {
    let mut command = xtask(root)?;
    for (name, _) in std::env::vars_os() {
        let text = name.to_string_lossy();
        if text != E2E_ENV_KEPT && E2E_ENV_PREFIXES.iter().any(|p| text.starts_with(p)) {
            command.env_remove(&name);
        }
    }
    Ok(command)
}

struct RunArgs {
    level: String,
    kind: String,
    max_hours: Option<f64>,
    vm_jobs: usize,
    allow_dirty: bool,
    force_kind: Option<String>,
    scheduled: bool,
    distros: Vec<String>,
    without: Vec<(String, String)>,
}

/// Pull `--without ID REASON` pairs out before the simple option parser; empty reasons are
/// refused like empty `--force-kind` reasons.
type Without = Vec<(String, String)>;
fn take_without(args: &[String]) -> Result<(Without, Vec<String>)> {
    let mut rest = Vec::new();
    let mut without = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--without" {
            let id = iter.next().context("--without needs an id and a reason: --without ID \"REASON\"")?.clone();
            let reason = iter.next().context("--without needs a reason: --without ID \"REASON\"")?.clone();
            ensure!(!id.trim().is_empty(), "--without needs a non-empty id");
            ensure!(!reason.trim().is_empty(), "--without needs a non-empty reason");
            without.push((id, reason));
        } else {
            rest.push(arg.clone());
        }
    }
    Ok((without, rest))
}

fn gate_run(args: &[String]) -> Result<()> {
    let original = args.to_vec();
    let (without, args) = take_without(args)?;
    let (positional, options) = parse(
        &args,
        &["--level", "--kind", "--max-hours", "--vm-jobs", "--force-kind"],
        &["--allow-dirty", "--scheduled", "--updated"],
    )?;
    let root = crate::util::repo::repo_root()?;
    // `--updated` is the run a `--scheduled` run starts after updating the worktree; it holds
    // the lock by descriptor, and says so only through that descriptor.
    let updated = options.contains_key("--updated");
    let held = if updated {
        inherited_lock()?;
        None
    } else {
        Some(lock(true)?)
    };
    if options.contains_key("--scheduled") && !updated {
        let parent = held.as_ref().expect("the parent run holds the lock");
        // The run it starts, which compiles the gate first, is part of this turn.
        let _turn = turn::take(&turn::command_line())?;
        return scheduled_update(&root, &original, parent);
    }
    let gate_tree = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(GATE_WORKTREE));
    if gate_tree.and_then(|tree| fs::canonicalize(tree).ok()) != fs::canonicalize(&root).ok() {
        eprintln!(
            "[warn] not the gate worktree: this run fails if HEAD moves here; where others commit, run it in \
             ~/{GATE_WORKTREE} (`cargo xtask gate timer install` creates it, with the timers)"
        );
    }
    let all = distro_contract::distro_ids(&root);
    for d in &positional {
        ensure!(
            all.contains(d),
            "'{d}' is not a distro; the distros are {}",
            all.join(", ")
        );
    }
    let run = RunArgs {
        level: options
            .get("--level")
            .cloned()
            .unwrap_or_else(|| "nightly".into()),
        kind: options
            .get("--kind")
            .cloned()
            .unwrap_or_else(|| "full".into()),
        max_hours: options
            .get("--max-hours")
            .map(|h| {
                h.parse::<f64>()
                    .with_context(|| format!("--max-hours {h} is not a number"))
            })
            .transpose()?,
        vm_jobs: options
            .get("--vm-jobs")
            .cloned()
            .or_else(|| std::env::var("XTASK_VM_JOBS").ok())
            .map(|j| {
                j.parse::<usize>()
                    .with_context(|| format!("--vm-jobs {j} is not a positive integer"))
            })
            .transpose()?
            .unwrap_or(1)
            .clamp(1, 4),
        allow_dirty: options.contains_key("--allow-dirty"),
        force_kind: options.get("--force-kind").cloned(),
        scheduled: options.contains_key("--scheduled"),
        distros: if positional.is_empty() {
            all
        } else {
            positional
        },
        without,
    };
    ensure!(
        run.kind == "full" || run.kind == "relock",
        "--kind is full or relock, not {}",
        run.kind
    );
    if let Some(reason) = &run.force_kind {
        ensure!(
            run.kind == "relock",
            "--force-kind keeps --kind relock; give --kind relock with it"
        );
        ensure!(
            !reason.trim().is_empty(),
            "--force-kind needs a reason; the report records it"
        );
    }
    // With the gate lock held, and before the tree is read or the time limit starts.
    let _turn = turn::take(&turn::command_line())?;
    let matrix = load_matrix(&root)?;
    check_matrix(&root)?;
    let level = matrix.level(&run.level)?;

    let commit = git(&root, &["rev-parse", "HEAD"])?;
    let last: Option<Value> = fs::read(last_path()?)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok());
    let mut distros = run.distros.clone();
    if run.scheduled {
        if let Some(last) = &last
            && last["commit"].as_str() == Some(commit.as_str())
            && last["level"].as_str() == Some(run.level.as_str())
            && last["cut"].is_null()
        {
            eprintln!(
                "[info] skipping: {commit} is the commit of the last {} report ({}); nothing new to check",
                run.level,
                last["report"].as_str().unwrap_or("?")
            );
            return Ok(());
        }
        // The distro the time limit cut last time goes first.
        if let Some(cut) = last.as_ref().and_then(|l| l["cut"].as_str())
            && let Some(at) = distros.iter().position(|d| d == cut)
        {
            let d = distros.remove(at);
            distros.insert(0, d);
        }
    }

    let id = format!("{}-{}", utc_now().replace([':', '-'], ""), &commit[..12]);
    let dir = reports_dir()?.join(&id);
    fs::create_dir_all(dir.join("logs")).with_context(|| format!("creating {}", dir.display()))?;
    let dirty_paths = git(
        &root,
        &["status", "--porcelain", "--ignore-submodules=none"],
    )?;
    let dirty = !dirty_paths.is_empty();
    let start_status = git(
        &root,
        &["status", "--porcelain", "--ignore-submodules=none"],
    )?;
    let mut report = Report {
        dir: dir.clone(),
        root: root.clone(),
        head: commit.clone(),
        status: start_status,
        value: json!({
            "id": id,
            "level": run.level,
            "kind": run.kind,
            "kind_reason": Value::Null,
            "commit": commit,
            "dirty": dirty,
            "worktree": root,
            "distros": distros,
            "started": utc_now(),
            "finished": Value::Null,
            "steps": [],
            "products": [],
            "cells": [],
            "facts": {},
            "overrides": [],
        }),
    };
    report.save()?;
    eprintln!("[info] gate report: {}", dir.display());
    for (id, reason) in &run.without {
        report.push(
            "overrides",
            json!({ "what": "--without", "detail": format!("{id}: {reason}") }),
        )?;
    }

    // 1. git facts.
    if dirty {
        let count = dirty_paths.lines().count();
        if !run.allow_dirty {
            let message = format!(
                "the tree has uncommitted changes ({count} paths, `git status`); commit them and run again, or pass \
                 --allow-dirty (the report records it, and release publish takes no dirty report)"
            );
            report.push(
                "steps",
                json!({ "name": "git facts", "status": "fail", "detail": message }),
            )?;
            finish(&mut report, None)?;
            bail!("{message}");
        }
        report.push(
            "overrides",
            json!({ "what": "--allow-dirty", "detail": format!("{count} uncommitted paths") }),
        )?;
    }
    report.push("steps", json!({ "name": "git facts", "status": "pass", "detail": format!("{commit}, dirty: {dirty}") }))?;

    // Whether this commit is the newest is asked once, for every distro that gets products,
    // before the long steps; the builds take the answer. A tree --allow-dirty let through is
    // refused at each product instead.
    let building: Vec<String> = distros.iter().filter(|d| !level.products_for(d).is_empty()).cloned().collect();
    if !building.is_empty() && !dirty {
        let result = crate::tasks::fresh::require_current(&root, &building, &run.without, true);
        let failed = result.as_ref().err().map(|e| format!("{e:#}"));
        step_entry(&mut report, "nothing of our own out of date", result, None)?;
        if let Some(message) = failed {
            finish(&mut report, None)?;
            notify(&format!("The {} gate did not start: a build is refused at {}", run.level, &commit[..12]), &dir);
            bail!("{message}");
        }
    }

    // The kind, from facts.
    decide_kind(&root, &run, &distros, &mut report)?;

    let started = Instant::now();
    let limit = run.max_hours.map(|h| Duration::from_secs_f64(h * 3600.0));
    let out_of_time = |started: &Instant| limit.is_some_and(|l| started.elapsed() >= l);

    // 2. Quick checks.
    let quick: [(&str, &str, Command); 4] = [
        ("cargo xtask check", "check", {
            let mut c = xtask(&root)?;
            // A gate's evidence is what this run saw, not an earlier pass.
            c.args(["check", "--again"]);
            for distro in &distros {
                c.args(["--distro", distro]);
            }
            c
        }),
        ("cargo xtask check tui --skip-scripts", "check-tui", {
            let mut c = xtask(&root)?;
            // The sweep above just ran the package scripts; don't pay them twice.
            c.args(["check", "tui", "--skip-scripts"]);
            c
        }),
        ("cargo deny check licenses advisories", "deny", {
            let mut c = Command::new("cargo");
            c.current_dir(&root)
                .args(["deny", "check", "licenses", "advisories"]);
            c
        }),
        // Against the recmcp that `cargo xtask check` just built; needs node and npm.
        ("recmcp MCP conformance tests", "conformance", {
            let mut c = Command::new("sh");
            c.current_dir(&root)
                .arg("tools/recmcp/scripts/conformance.sh");
            c
        }),
    ];
    for (name, log, command) in quick {
        let log = report.logs().join(format!("{log}.log"));
        step_entry(&mut report, name, logged(command, &log), Some(&log))?;
    }

    // 3. Host checks: the host-tools scenario and `check privileged` (21, part 1).
    report.push(
        "steps",
        json!({ "name": "host checks", "status": "skipped",
                "detail": "the host-tools scenario and `cargo xtask check privileged` are part 1 of \
                           docs/production-readiness-designs/21-testing-and-ci.md, not built yet" }),
    )?;

    // 4. Recipe e2e with Ginux.
    if level.recipe_e2e {
        let log = report.logs().join("recipe-e2e.log");
        let result = recipe_e2e(&root, &matrix.recipe, &log);
        step_entry(&mut report, "recipe e2e", result, Some(&log))?;
    }

    // sudo for product builds.
    let sudo = if unsafe { libc::geteuid() } == 0 {
        Ok(())
    } else {
        let ok = Command::new("sudo")
            .args(["-n", "true"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status();
        match ok {
            Ok(s) if s.success() => Ok(()),
            _ => Err(anyhow::anyhow!(
                "sudo needs a password, so the builder (which needs root: the Ginux coordinator runs privileged) \
                 cannot start; configure passwordless sudo for this user (`sudo -n true` must succeed)"
            )),
        }
    };
    let sudo_ok = sudo.is_ok();
    step_entry(&mut report, "sudo -n true (product builds)", sudo, None)?;

    // 5 and 6, per distro: products, then cells.
    let mut cut = None;
    for distro in &distros {
        // The release this run built for the distro, and when that build started.
        let mut built_release: Option<(Value, String)> = None;
        // Hoist the git-tip / freshness check once per distro instead of once per product.
        let mut distro_current: Option<std::result::Result<(), String>> = None;
        let distro_products = level.products_for(distro);
        for product in distro_products {
            let name = product.name();
            if cut.is_some() || out_of_time(&started) {
                cut.get_or_insert_with(|| distro.clone());
                report.push("products", json!({ "distro": distro, "product": name, "status": "not-run", "detail": "time limit reached" }))?;
                continue;
            }
            if !sudo_ok {
                report.push("products", json!({ "distro": distro, "product": name, "status": "fail", "detail": "sudo -n true failed; see the step" }))?;
                continue;
            }
            let log = report.logs().join(format!("build-{distro}-{name}.log"));
            let entry = match reusable_product(&root, distro, product, &commit) {
                // Taking an earlier build is refused for the same reasons as
                // `cargo xtask build`.
                Ok(entry) => {
                    let current = distro_current.get_or_insert_with(|| {
                        crate::tasks::fresh::require_current(
                            &root,
                            std::slice::from_ref(distro),
                            &run.without,
                            true,
                        )
                        .map_err(|e| format!("{e:#}"))
                    });
                    match current {
                        Ok(()) => {
                            eprintln!(
                                "[info] {distro}: {name} {}",
                                entry["detail"].as_str().unwrap_or_default()
                            );
                            entry
                        }
                        Err(e) => {
                            json!({ "distro": distro, "product": name, "status": "fail", "detail": e.clone() })
                        }
                    }
                }
                Err(why) => {
                    // `build release` also builds test-release; take that one when it is safe.
                    let adopted = match (&built_release, product) {
                        (Some((release, since)), ProductId::TestRelease) => {
                            match adopt_test_release(&root, distro, release, since) {
                                Ok(entry) => {
                                    eprintln!(
                                        "[info] {distro}: {name} {}",
                                        entry["detail"].as_str().unwrap_or_default()
                                    );
                                    Some(entry)
                                }
                                Err(e) => {
                                    eprintln!("[info] {distro}: not taking the {name} the release build made: {e:#}");
                                    None
                                }
                            }
                        }
                        _ => None,
                    };
                    match adopted {
                        Some(entry) => entry,
                        None => {
                            eprintln!("[info] {distro}: building {name}: {why:#}");
                            let since = runs::now_rfc3339();
                            let entry = build_product(&root, distro, product, &log, &run.without);
                            if product == ProductId::Release && entry["status"] == "pass" {
                                built_release = Some((entry.clone(), since));
                            }
                            entry
                        }
                    }
                }
            };
            if product == ProductId::Release && entry["status"] == "pass" {
                let fact = recab_fact(Path::new(entry["release_dir"].as_str().unwrap_or_default()));
                report.value["facts"][format!("recab_on_updated_disk/{distro}")] = json!(fact);
            }
            report.push("products", entry)?;
        }
        if let Err(e) = attach_container_to_release(&mut report, distro) {
            report.push(
                "steps",
                json!({ "name": format!("container attach ({distro})"), "status": "fail", "detail": format!("{e:#}") }),
            )?;
        }
        let distro_cells: Vec<&Cell> = level.cells.iter().filter(|c| c.runs_on(distro)).collect();
        if run.vm_jobs <= 1 || distro_cells.len() <= 1 {
            for cell in distro_cells {
                if cut.is_some() || out_of_time(&started) {
                    cut.get_or_insert_with(|| distro.clone());
                    report.push(
                        "cells",
                        cell_json(
                            distro,
                            cell,
                            "not-run",
                            Some("time limit reached".into()),
                            None,
                        ),
                    )?;
                    continue;
                }
                let entry = run_cell(&root, distro, cell, &report.logs())?;
                report.push("cells", entry)?;
            }
        } else {
            // Schedule independent cells concurrently across up to `run.vm_jobs`
            // workers while preserving install-before-consumer ordering,
            // preventing two cells of the same scenario from colliding on
            // `<distro>-<scenario>` libvirt domain names, and reporting
            // deterministically in input order.
            #[derive(Clone, Copy, PartialEq, Eq)]
            enum CellState {
                Pending,
                Running,
                Done,
            }
            struct Scheduler {
                states: Vec<CellState>,
                results: Vec<Option<Result<Value>>>,
            }
            let logs = report.logs();
            let workers = run.vm_jobs.min(distro_cells.len());
            let sched = std::sync::Mutex::new(Scheduler {
                states: vec![CellState::Pending; distro_cells.len()],
                results: (0..distro_cells.len()).map(|_| None).collect(),
            });
            let cvar = std::sync::Condvar::new();
            let hit_limit = std::sync::atomic::AtomicBool::new(cut.is_some());
            std::thread::scope(|s| {
                for _ in 0..workers {
                    let distro_cells = &distro_cells;
                    let sched = &sched;
                    let cvar = &cvar;
                    let hit_limit = &hit_limit;
                    let root = &root;
                    let logs = &logs;
                    s.spawn(move || loop {
                        let (idx, timed_out) = {
                            let mut guard = sched.lock().unwrap_or_else(|e| e.into_inner());
                            loop {
                                if !guard.states.contains(&CellState::Pending) {
                                    return;
                                }
                                let limit = hit_limit.load(std::sync::atomic::Ordering::Relaxed)
                                    || out_of_time(&started);
                                if limit {
                                    hit_limit.store(true, std::sync::atomic::Ordering::Relaxed);
                                    if let Some(i) = guard
                                        .states
                                        .iter()
                                        .position(|&st| st == CellState::Pending)
                                    {
                                        guard.states[i] = CellState::Running;
                                        break (i, true);
                                    }
                                }
                                let runnable = (0..distro_cells.len()).find(|&j| {
                                    if guard.states[j] != CellState::Pending {
                                        return false;
                                    }
                                    let cell = distro_cells[j];
                                    let same_scenario_running = (0..distro_cells.len()).any(|k| {
                                        guard.states[k] == CellState::Running
                                            && distro_cells[k].scenario == cell.scenario
                                    });
                                    if same_scenario_running {
                                        return false;
                                    }
                                    let blocked_by_earlier = (0..j).any(|i| {
                                        if guard.states[i] == CellState::Done {
                                            return false;
                                        }
                                        let earlier = distro_cells[i];
                                        let same_target = earlier.mode == cell.mode
                                            && earlier.flavour == cell.flavour;
                                        if !same_target {
                                            return false;
                                        }
                                        // Non-install consumers wait on earlier Install
                                        // producers; an Install waits on any earlier
                                        // same-target cell before overwriting the disk.
                                        cell.scenario == ScenarioId::Install
                                            || earlier.scenario == ScenarioId::Install
                                    });
                                    !blocked_by_earlier
                                });
                                if let Some(i) = runnable {
                                    guard.states[i] = CellState::Running;
                                    break (i, false);
                                }
                                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        let cell = distro_cells[idx];
                        let res = if timed_out {
                            Ok(cell_json(
                                distro,
                                cell,
                                "not-run",
                                Some("time limit reached".into()),
                                None,
                            ))
                        } else {
                            run_cell(root, distro, cell, logs)
                        };
                        let mut guard = sched.lock().unwrap_or_else(|e| e.into_inner());
                        guard.results[idx] = Some(res);
                        guard.states[idx] = CellState::Done;
                        cvar.notify_all();
                    });
                }
            });
            if hit_limit.load(std::sync::atomic::Ordering::Relaxed) {
                cut.get_or_insert_with(|| distro.clone());
            }
            for slot in sched.into_inner().unwrap_or_else(|e| e.into_inner()).results {
                let entry = slot
                    .context("gate cell worker did not produce a result")??;
                report.push("cells", entry)?;
            }
        }
    }

    // 7. desktop-apps stories against stand-ins (the CI job's commands, 21 part 1).
    report.push(
        "steps",
        json!({ "name": "desktop-apps stories", "status": "skipped",
                "detail": "the desktop-apps stories job is part 1 of docs/production-readiness-designs/21-testing-and-ci.md, \
                           not built yet; the gate runs the same commands once it exists" }),
    )?;

    let passed = finish(&mut report, cut.clone())?;
    if !passed {
        notify(
            &format!("The {} gate did not pass on {}", run.level, &commit[..12]),
            &dir,
        );
    }
    prune_reports(&root)?;
    print_summary(&report.value);
    ensure!(
        passed,
        "the gate did not pass; see {}",
        dir.join("report.md").display()
    );
    Ok(())
}

fn step_entry(
    report: &mut Report,
    name: &str,
    result: Result<()>,
    log: Option<&Path>,
) -> Result<()> {
    let (status, detail) = match &result {
        Ok(()) => ("pass", Value::Null),
        Err(e) => ("fail", json!(format!("{e:#}"))),
    };
    eprintln!("[{}] {name}", if status == "pass" { "ok" } else { "fail" });
    report.push(
        "steps",
        json!({ "name": name, "status": status, "detail": detail, "log": log }),
    )
}

/// Step 4: `cargo test --release --features <features> --test …` of tools/recipe, with the
/// worker and test binary the run just built (RECIPE_WORKER_BIN, RECIPE_TEST_BIN).
fn recipe_e2e(root: &Path, step: &RecipeStep, log: &Path) -> Result<()> {
    let missing: Vec<&str> = RECIPE_ENV
        .iter()
        .copied()
        .filter(|name| std::env::var_os(name).is_none_or(|v| v.is_empty()))
        .collect();
    ensure!(
        missing.is_empty(),
        "{} not set: Recipe's e2e suites need the Ginux tools, the verified image and the sudoers rule; run \
         `recipe runtime stage` (docs/recipe-local-validation.md) and give the gate its environment: export \
         them in this shell, or, for the timers, set them in ~/{ENV_FILE}",
        missing.join(", ")
    );
    let recipe_dir = root.join("tools/recipe");
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("target"));
    let features = step.features.join(",");
    let mut build = Command::new("cargo");
    build.current_dir(&recipe_dir).args([
        "build",
        "--release",
        "-p",
        "levitate-recipe",
        "--bin",
        "recipe",
        "--features",
        &features,
    ]);
    let build_log = log.with_file_name("recipe-e2e-build.log");
    logged(build, &build_log)?;
    let worker = target.join("release/recipe");
    ensure!(
        worker.is_file(),
        "the build left no {}; see {}",
        worker.display(),
        build_log.display()
    );
    // The suite runs this checkout's builder (RECIPE_TEST_BUILDER) and the key
    // below names its content. Build it first, exactly as the products' step
    // does: a builder left by an older commit would be tested in its place, and
    // the pass would be keyed to a file that step replaces.
    crate::util::repo::cargo_bin(root, "distro-builder", "distro-builder")?;
    // Cache the suite's pass by content, not by wall time: the expensive part
    // is running the three suites (about 10 minutes); rebuilding unchanged
    // test binaries is quick. Every input that can change the outcome is in
    // the key: both source commits, the built worker, and the Recipe/Ginux
    // images and directories its tests use.
    let stamp = root.join(".artifacts/recipe-e2e-pass");
    let mut key_parts = vec![
        format!("features={features}"),
        format!("recipe={}", git(&recipe_dir, &["rev-parse", "HEAD"])?),
        format!("ginux={}", git(&root.join("tools/ginux"), &["rev-parse", "HEAD"])?),
        format!("distro={}", git(root, &["rev-parse", "HEAD:distro"])?),
        format!("recipes={}", git(&root.join("recipes"), &["rev-parse", "HEAD"])?),
        format!("worker={}", sha256_file(&worker)?),
    ];
    for name in [
        "RECIPE_GINUX",
        "RECIPE_IMAGE",
        "RECIPE_IMAGE_LAYOUT",
        "RECIPE_MINIMAL_IMAGE",
        "RECIPE_MINIMAL_IMAGE_LAYOUT",
        "RECIPE_GINUX_STATE_ROOT",
        "RECIPE_GINUX_RUN_ROOT",
        "RECIPE_OUTPUT_TIMEOUT_SECS",
        "GINUX_INSTANCE_HELPER",
        "GINUX_IMAGE_TOOL",
        "GINUX_RUNTIME",
        "RECIPE_TEST_BUILDER",
        "RECIPE_TEST_REPO_ROOT",
    ] {
        let Some(value) = std::env::var_os(name) else { continue };
        let text = value.to_string_lossy().into_owned();
        let content = if Path::new(&text).is_file() {
            sha256_file(Path::new(&text))?
        } else {
            String::new()
        };
        key_parts.push(format!("{name}={text};{content}"));
    }
    let key = key_parts.join("\n");
    if fs::read_to_string(&stamp).ok().as_deref() == Some(key.as_str()) {
        use std::io::Write as _;
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(log) {
            let _ = writeln!(file, "cached: recipe e2e already passed for these recipe/ginux/input digests");
        }
        return Ok(());
    }
    // The receipt_migration cases refuse root (a system change as root uses
    // the computer's /var/lib/recipe): run them first as the current user.
    let mut receipt = Command::new("cargo");
    receipt
        .current_dir(&recipe_dir)
        .args(["test", "--release", "-p", "levitate-recipe", "--features", &features, "--test", "e2e"])
        .arg("receipt_migration::")
        .env("RECIPE_WORKER_BIN", &worker)
        .env("RECIPE_TEST_BIN", &worker);
    logged_append(receipt, log)?;
    // The public library case runs as the calling user and sets nothing
    // itself: it expects the runner to look like a worker invocation.
    let mut library = Command::new("cargo");
    library
        .current_dir(&recipe_dir)
        .args(["test", "--release", "-p", "levitate-recipe", "--features", &features, "--test", "library_backend"])
        .env("RECIPE_WORKER", "1")
        .env("RECIPE_INVOCATION", "spoofed-public-call")
        .env("RECIPE_WORKER_BIN", &worker)
        .env("RECIPE_TEST_BIN", &worker);
    logged_append(library, log)?;
    // The rest import throwaway OCI layouts into private state roots and
    // forge console lines: they need root, and as root Recipe runs Ginux's
    // helper directly instead of its guard, which pins one state root. A
    // root host run drops to a dedicated uid that cannot enter a home
    // directory closed to other users, so it gets a world-readable copy of
    // the worker binary.
    use std::os::unix::fs::PermissionsExt;
    let root_worker = std::env::temp_dir().join(format!("levitate-gate-recipe-{}", std::process::id()));
    fs::copy(&worker, &root_worker).with_context(|| format!("copying {} to {}", worker.display(), root_worker.display()))?;
    fs::set_permissions(&root_worker, fs::Permissions::from_mode(0o755))?;
    let worker_env: Vec<std::ffi::OsString> = [("RECIPE_WORKER_BIN", root_worker.as_os_str()), ("RECIPE_TEST_BIN", root_worker.as_os_str())]
        .into_iter()
        .map(|(name, value)| {
            let mut pair = std::ffi::OsString::from(format!("{name}="));
            pair.push(value);
            pair
        })
        .collect();
    let mut args: Vec<std::ffi::OsString> = vec![
        "test".into(),
        "--release".into(),
        "-p".into(),
        "levitate-recipe".into(),
        "--features".into(),
        features.clone().into(),
    ];
    for t in &step.tests {
        if t == "library_backend" {
            continue;
        }
        args.push("--test".into());
        args.push(t.into());
    }
    args.push("--".into());
    // The suite's shared-state leak checks race when all 175 cases run at
    // once; four at a time is the rate the suite was validated at.
    args.push("--test-threads=4".into());
    args.push("--skip".into());
    args.push("receipt_migration::".into());
    let result = if unsafe { libc::geteuid() } != 0 {
        let mut test = Command::new("sudo");
        test.current_dir(&recipe_dir).arg("-n").arg("env");
        for name in [
            "PATH",
            "HOME",
            "CARGO_HOME",
            "RUSTUP_HOME",
            "RUSTUP_TOOLCHAIN",
            "CARGO_TARGET_DIR",
            "RECIPE_GINUX",
            "RECIPE_IMAGE",
            "RECIPE_IMAGE_LAYOUT",
            "RECIPE_MINIMAL_IMAGE",
            "RECIPE_MINIMAL_IMAGE_LAYOUT",
            "RECIPE_GINUX_STATE_ROOT",
            "RECIPE_GINUX_RUN_ROOT",
            "GINUX_IMAGE_TOOL",
            "GINUX_RUNTIME",
            "TMPDIR",
            "RECIPE_TEST_BUILDER",
            "RECIPE_TEST_REPO_ROOT",
        ] {
            if let Some(value) = std::env::var_os(name) {
                let mut pair = std::ffi::OsString::from(format!("{name}="));
                pair.push(value);
                test.arg(pair);
            }
        }
        let helper = std::env::var_os("GINUX_INSTANCE_HELPER")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| std::ffi::OsString::from("/usr/libexec/ginux/ginux-helper"));
        let mut pair = std::ffi::OsString::from("GINUX_INSTANCE_HELPER=");
        pair.push(helper);
        test.arg(pair);
        test.args(&worker_env).arg("cargo").args(&args);
        logged_append(test, log)
    } else {
        let mut test = Command::new("cargo");
        test.current_dir(&recipe_dir).args(&args).args(&worker_env);
        logged_append(test, log)
    };
    let _ = fs::remove_file(&root_worker);
    if result.is_ok() {
        if let Some(parent) = stamp.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&stamp, &key).with_context(|| format!("writing {}", stamp.display()))?;
    }
    result
}

/// HEAD when the tree, submodules included, has no uncommitted change; None when it has.
fn clean_commit(root: &Path) -> Result<Option<String>> {
    let status = git(root, &["status", "--porcelain", "--ignore-submodules=none"])?;
    Ok(if status.is_empty() {
        Some(git(root, &["rev-parse", "HEAD"])?)
    } else {
        None
    })
}

/// Ok when `built` is `checked` or an ancestor of it and every path that differs between them
/// is in [`TEST_ONLY`]; the error says why not. Read from git each time, never from a report.
fn only_tests_changed(root: &Path, built: &str, checked: &str) -> Result<()> {
    for commit in [built, checked] {
        ensure!(is_commit(commit), "'{commit}' is not a 40-character lowercase hex commit");
    }
    if built == checked {
        return Ok(());
    }
    git(root, &["merge-base", "--is-ancestor", built, checked])
        .map_err(|_| anyhow::anyhow!("{built} is not an ancestor of {checked} in this checkout (git fetch, if it lacks one of them)"))?;
    let changed = git(
        root,
        &["diff-tree", "-r", "-z", "--name-only", "--no-renames", "--ignore-submodules=none", built, checked],
    )?;
    let others: Vec<&str> = changed
        .split('\0')
        .filter(|path| !path.is_empty())
        .filter(|path| {
            !TEST_ONLY
                .iter()
                .any(|t| if t.ends_with('/') { path.starts_with(t) } else { path == t })
        })
        .collect();
    ensure!(
        others.is_empty(),
        "{} of the paths that differ between {built} and {checked} are not test code: {}",
        others.len(),
        others.iter().take(8).copied().collect::<Vec<_>>().join(", ")
    );
    Ok(())
}

/// How [`build_product`] builds a product, as text. A report records it, and a product built
/// another way is not reused. It covers the command and the LEVITATE_* variables the builder
/// can read (the Secure Boot key, the licence and loader overrides) with the contents of the
/// files they name, those as a digest.
fn build_rule(args: &[&str]) -> String {
    let mut variables: Vec<String> = std::env::vars_os()
        .map(|(name, value)| (name.to_string_lossy().into_owned(), value))
        .filter(|(name, _)| {
            name.starts_with("LEVITATE_") && !name.starts_with("LEVITATE_GATE_") && !name.starts_with("LEVITATE_RELEASE_")
        })
        .map(|(name, value)| {
            let path = Path::new(&value);
            let content = match path.is_file().then(|| sha256_file(path)) {
                None => String::new(),
                Some(Ok(sha)) => sha,
                // Never equal to a recorded one, so the product is built again.
                Some(Err(e)) => format!("unreadable at {}: {e:#}", utc_now()),
            };
            format!("{name}={};{content}", value.to_string_lossy())
        })
        .collect();
    variables.sort();
    let digest: String = Sha256::digest(variables.join("\0").as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!(
        "cargo xtask {}; without {} but {E2E_ENV_KEPT}; LEVITATE_* {digest}",
        args.join(" "),
        E2E_ENV_PREFIXES.join("*, ") + "*"
    )
}

/// The SHA-256 of every file under a product's run directory, and where its links point.
///
/// A link is recorded by its target, not by what the target holds on this host:
/// `test-hooks` carries links into the guest root (for example OpenRC's
/// `/etc/runlevels/default/sshd -> /etc/init.d/sshd`), which need not exist at
/// the same absolute path on the machine running the gate.
fn product_files(dir: &Path) -> Result<Value> {
    use std::os::unix::fs::MetadataExt;
    let mut files = BTreeMap::new();
    // The run directory holds hard links to the same images; each is read once.
    let mut known: BTreeMap<(u64, u64), String> = BTreeMap::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(&folder).with_context(|| format!("reading {}", folder.display()))? {
            let path = entry?.path();
            let meta = fs::symlink_metadata(&path)?;
            let content = if meta.is_dir() {
                pending.push(path);
                continue;
            } else if meta.is_symlink() {
                format!("-> {}", fs::read_link(&path)?.display())
            } else {
                let id = (meta.dev(), meta.ino());
                match known.get(&id) {
                    Some(sha) => sha.clone(),
                    None => {
                        let sha = sha256_file(&path)?;
                        known.insert(id, sha.clone());
                        sha
                    }
                }
            };
            let name = path.strip_prefix(dir).unwrap_or(&path).display().to_string();
            files.insert(name, content);
        }
    }
    Ok(json!(files))
}

/// Build `product` and describe the run it left. When the tree was clean at one commit before
/// and after the build, the entry also records what [`reusable_product`] needs: that commit
/// (only the release product's own files name one), how it was built, and its files.
fn build_product(root: &Path, distro: &str, product: ProductId, log: &Path, without: &[(String, String)]) -> Value {
    let name = product.name();
    let mut args: Vec<String> = vec!["build".into(), name.into(), distro.into()];
    for (id, reason) in without {
        args.extend(["--without".into(), id.clone(), reason.clone()]);
    }
    let before = clean_commit(root);
    let built = xtask_without_e2e_env(root).and_then(|mut command| {
        command.args(&args).env(crate::tasks::fresh::GATE_BUILD_ENV, "1");
        logged(command, log)
    });
    if let Err(e) = built {
        return json!({ "distro": distro, "product": name, "status": "fail", "detail": format!("{e:#}"), "log": log });
    }
    let mut entry = product_entry(root, distro, product, log);
    if entry["status"] == "pass"
        && let (Ok(Some(before)), Ok(Some(after))) = (before, clean_commit(root))
        && before == after
    {
        match product_files(Path::new(entry["run"].as_str().unwrap_or_default())) {
            Ok(files) => {
                entry["source_commit"] = json!(before);
                // Waivers only let the build start; they do not change the
                // product's build command, so a later run with another
                // waiver can reuse the same files.
                entry["build"] = json!(build_rule(&["build", name, distro]));
                entry["files"] = files;
            }
            Err(e) => eprintln!("[warn] {distro}: {name} cannot be reused by a later run: {e:#}"),
        }
    }
    entry
}

/// The test-release that this gate run's own `build release` made, as a report entry, so that it
/// is not built a second time. `release` is the entry of that build and `since` the time it
/// started. Only when the build recorded a clean tree at one commit (`source_commit`), that is
/// still the commit being gated, and the newest successful test-release run was created after
/// the build started; the error says which does not hold.
fn adopt_test_release(root: &Path, distro: &str, release: &Value, since: &str) -> Result<Value> {
    ensure!(
        release["status"] == "pass" && release["source_commit"].is_string(),
        "the release build did not record a clean tree at one commit"
    );
    let commit = release["source_commit"].as_str().unwrap_or_default();
    ensure!(
        clean_commit(root)?.as_deref() == Some(commit),
        "the tree is not clean at {commit} now"
    );
    let product = ProductId::TestRelease;
    let (dir, manifest) = runs::latest_success(&runs::release_dir(root, distro, product))?
        .context("it has no successful build here")?;
    ensure!(
        manifest.created_at_utc.as_str() >= since,
        "its newest run {} was made at {}, before the release build started at {since}",
        dir.display(),
        manifest.created_at_utc
    );
    let log = Path::new(release["log"].as_str().unwrap_or_default());
    let mut entry = product_entry(root, distro, product, log);
    ensure!(
        entry["status"] == "pass" && entry["run"].as_str().map(Path::new) == Some(&dir),
        "its newest run is not {}",
        dir.display()
    );
    entry["source_commit"] = json!(commit);
    entry["build"] = json!(build_rule(&["build", "test-release", distro]));
    entry["files"] = product_files(&dir)?;
    entry["detail"] = json!(format!(
        "made by this run's release build ({}), run {}",
        log.display(),
        dir.display()
    ));
    Ok(entry)
}

/// The newest successful run of `product`, as a report entry, when it may stand for a build of
/// the clean HEAD `commit` ([`only_tests_changed`]); the error says why it has to be built.
fn reusable_product(root: &Path, distro: &str, product: ProductId, commit: &str) -> Result<Value> {
    let name = product.name();
    ensure!(
        clean_commit(root)?.as_deref() == Some(commit),
        "the tree has uncommitted changes"
    );
    // The newest one only: it is the one the cells take.
    let (dir, _) = runs::latest_success(&runs::release_dir(root, distro, product))?
        .context("it has no successful build here")?;
    let recorded = report_ids()?
        .iter()
        .filter_map(|id| read_report(id).ok())
        .find_map(|report| {
            report["products"]
                .as_array()?
                .iter()
                .find(|p| {
                    p["distro"] == distro
                        && p["product"] == name
                        && p["status"] == "pass"
                        && p["run"].as_str().map(Path::new) == Some(&dir)
                        && p["source_commit"].is_string()
                })
                .cloned()
        })
        .with_context(|| format!("no gate report records the commit its newest build {} was made from", dir.display()))?;
    let built = recorded["source_commit"].as_str().unwrap_or_default().to_owned();
    ensure!(
        recorded["build"] == build_rule(&["build", name, distro]),
        "{} was built another way ({})",
        dir.display(),
        recorded["build"].as_str().unwrap_or("not recorded")
    );
    only_tests_changed(root, &built, commit)?;
    if product == ProductId::Release {
        let manifest: Value = serde_json::from_slice(&fs::read(dir.join("release.json"))?)?;
        ensure!(
            manifest["source"]["commit"] == built.as_str() && manifest["source"]["dirty"] == false,
            "the release.json in {} does not name the clean commit {built}",
            dir.display()
        );
    }
    ensure!(
        product_files(&dir)? == recorded["files"],
        "the files in {} are not the ones its build left",
        dir.display()
    );
    let mut entry = recorded;
    entry["reused"] = json!(true);
    entry["detail"] = json!(format!("reused: built from {built}, run {}", dir.display()));
    Ok(entry)
}

/// The newest successful run of `product`, as a report entry.
fn product_entry(root: &Path, distro: &str, product: ProductId, log: &Path) -> Value {
    let name = product.name();
    let newest = runs::list(&runs::release_dir(root, distro, product))
        .ok()
        .and_then(|list| {
            list.into_iter()
                .find(|r| matches!(&r.manifest, Ok(m) if m.status == RunStatus::Success))
        });
    let Some(run) = newest else {
        return json!({ "distro": distro, "product": name, "status": "fail", "log": log,
                       "detail": "the build exited 0 but left no successful run" });
    };
    let mut entry =
        json!({ "distro": distro, "product": name, "status": "pass", "run": run.dir, "log": log });
    if product == ProductId::Release {
        entry["release_dir"] = json!(run.dir);
        match find_iso(&run.dir).and_then(|iso| sha256_file(&iso)) {
            Ok(sha) => entry["iso_sha256"] = json!(sha),
            Err(e) => {
                entry["status"] = json!("fail");
                entry["detail"] = json!(format!("{e:#}"));
            }
        }
        if let Ok(bytes) = fs::read(run.dir.join("release.json"))
            && let Ok(manifest) = serde_json::from_slice::<Value>(&bytes)
        {
            entry["release_serial"] = manifest["serial"].clone();
            entry["version"] = manifest["version"].clone();
        }
    }
    if product == ProductId::Container {
        match crate::tasks::release::verify_container_archive(Path::new(&run.dir)) {
            Ok(Some(info)) => {
                entry["container_digest"] = json!(info.digest);
                entry["container_sha256"] = json!(info.sha256);
                entry["container_size"] = json!(info.size);
            }
            Ok(None) => {
                entry["status"] = json!("fail");
                entry["detail"] = json!("the container run has no acornoci.oci.tar");
            }
            Err(e) => {
                entry["status"] = json!("fail");
                entry["detail"] = json!(format!("{e:#}"));
            }
        }
    }
    entry
}

/// Put the AcornOCI archive from this run's `container` product into the
/// AcornOS release folder, so the signed manifest and the website carry the
/// image built and tested with this release.
fn attach_container_to_release(report: &mut Report, distro: &str) -> Result<()> {
    if distro != "acorn" {
        return Ok(());
    }
    let products = report.value["products"]
        .as_array_mut()
        .context("the report has no products list")?;
    let Some(container) = products
        .iter()
        .find(|p| {
            p["distro"] == distro
                && p["product"] == ProductId::Container.name()
                && p["status"] == "pass"
        })
        .cloned()
    else {
        return Ok(());
    };
    let Some(release_index) = products.iter().position(|p| {
        p["distro"] == distro && p["product"] == ProductId::Release.name() && p["status"] == "pass"
    }) else {
        return Ok(());
    };
    let container_run = PathBuf::from(container["run"].as_str().unwrap_or_default());
    let release_dir = PathBuf::from(products[release_index]["release_dir"].as_str().unwrap_or_default());
    let expected = container["container_digest"].as_str().unwrap_or_default();
    let info = crate::tasks::release::verify_container_archive(&container_run)?
        .with_context(|| format!("{} holds no container image", container_run.display()))?;
    ensure!(
        info.digest == expected,
        "the container run {} changed after the report recorded its digest",
        container_run.display()
    );
    for name in ["acornoci.oci.tar", "acornoci.oci.tar.digest"] {
        let src = container_run.join(name);
        let dst = release_dir.join(name);
        fs::copy(&src, &dst).with_context(|| format!("copying {} to {}", src.display(), dst.display()))?;
    }
    if products[release_index].get("files").is_some() {
        products[release_index]["files"] = product_files(&release_dir)?;
    }
    report.save()
}

fn cell_json(
    distro: &str,
    cell: &Cell,
    status: &str,
    detail: Option<String>,
    log: Option<&Path>,
) -> Value {
    json!({
        "distro": distro,
        "line": cell.line,
        "scenario": cell.scenario.key(),
        "mode": cell.mode.to_string(),
        "flavour": cell.flavour.to_string(),
        "driver": cell.driver.as_str(),
        "status": status,
        "detail": detail,
        "log": log,
        "rerun": cell.command(distro),
    })
}

/// Step 6, one cell: `cargo xtask test … --json`, then the run its result came from: the one it
/// made, or the earlier one it names for a cached result.
fn run_cell(root: &Path, distro: &str, cell: &Cell, logs: &Path) -> Result<Value> {
    let log = logs.join(format!(
        "cell-{distro}-{}-{}-{}-{}-line{}.log",
        cell.scenario.key(),
        cell.mode,
        cell.flavour,
        cell.driver,
        cell.line
    ));
    let mut command = xtask_without_e2e_env(root)?;
    command.args([
        "test",
        cell.scenario.key(),
        distro,
        "--mode",
        &cell.mode.to_string(),
        "--flavour",
        &cell.flavour.to_string(),
        "--driver",
        cell.driver.as_str(),
        "--json",
    ]);
    let err = fs::File::create(&log).with_context(|| format!("creating {}", log.display()))?;
    eprintln!("[info] {distro}: {}", cell.label());
    let output = command
        .stdin(Stdio::null())
        .stderr(err)
        .output()
        .context("starting cargo xtask test")?;
    let summary: Option<Value> = serde_json::from_slice::<Value>(&output.stdout)
        .ok()
        .and_then(|v| v.as_array().and_then(|a| a.first().cloned()));
    let Some(summary) = summary else {
        return Ok(cell_json(
            distro,
            cell,
            "fail",
            Some(format!(
                "cargo xtask test printed no summary ({}); see the log",
                output.status
            )),
            Some(&log),
        ));
    };
    let status = summary["result"].as_str().unwrap_or("fail").to_owned();
    let mut entry = cell_json(
        distro,
        cell,
        &status,
        summary["detail"].as_str().map(str::to_owned),
        Some(&log),
    );
    if let Some(dir) = summary["run"].as_str() {
        entry["run"] = json!(dir);
        match runs::read(Path::new(dir)) {
            Ok(manifest) => {
                entry["fingerprint"] = json!(manifest.fingerprint);
                entry["evidence"] = json!(manifest.evidence);
            }
            Err(why) => entry["detail"] = json!(why),
        }
    }
    // A pass counts only with the record of a passing run of this very cell.
    if PASSED.contains(&status.as_str())
        && let Err(e) = passing_run(cell, summary["run"].as_str())
    {
        entry["status"] = json!("fail");
        entry["detail"] = json!(format!("{e:#}"));
    }
    let status = entry["status"].as_str().unwrap_or("fail");
    eprintln!("[{status}] {distro}: {}", cell.label());
    Ok(entry)
}

/// Ok when `run` is the record of a passing run of `cell`'s scenario, mode, flavour and driver.
fn passing_run(cell: &Cell, run: Option<&str>) -> Result<()> {
    let run = run.context("cargo xtask test said it passed and named no run")?;
    let manifest = runs::read(Path::new(run)).map_err(anyhow::Error::msg)?;
    // A run of an ISO records the ISO's flavour.
    let iso = cell.scenario.input_for(cell.flavour).iso;
    let flavour = iso.map_or(cell.flavour, ProductId::flavour);
    ensure!(
        manifest.status == RunStatus::Success
            && manifest.target_name == cell.scenario.key()
            && manifest.install_mode == Some(cell.mode.to_string())
            && manifest.flavour == Some(flavour)
            && (cell.scenario != ScenarioId::Install
                || manifest.driver.unwrap_or_default() == cell.driver),
        "cargo xtask test said it passed, but the run it names, {run}, is not a passing run of {}",
        cell.label()
    );
    Ok(())
}

/// Whether the release's base carries recab: an update then delivers it to both roots.
fn recab_fact(release_dir: &Path) -> String {
    // Fast path: the release directory carries a `rootfs-source` symlink to
    // the exact tree `base.tar.zst` was packed from — O(1) stat instead of
    // decompressing a 900 MB zstd archive.
    let tree = release_dir.join("rootfs-source");
    if tree.is_dir() {
        return if tree.join("usr/bin/recab").exists() {
            "release binary in both roots (base.tar.zst carries usr/bin/recab)".into()
        } else {
            "1.0 binary kept (recab is not in base.tar.zst)".into()
        };
    }
    let base = release_dir.join("base.tar.zst");
    let carries = (|| -> Result<bool> {
        let file = fs::File::open(&base)?;
        let mut archive = tar::Archive::new(zstd::Decoder::new(file)?);
        for entry in archive.entries()? {
            let path = entry?.path()?.into_owned();
            let path = path.strip_prefix("./").unwrap_or(&path);
            if path == Path::new("usr/bin/recab") {
                return Ok(true);
            }
        }
        Ok(false)
    })();
    match carries {
        Ok(true) => "release binary in both roots (base.tar.zst carries usr/bin/recab)".into(),
        Ok(false) => "1.0 binary kept (recab is not in base.tar.zst)".into(),
        Err(e) => format!("unknown: reading {} failed: {e:#}", base.display()),
    }
}

fn not_passed(value: &Value) -> Vec<&Value> {
    ["steps", "products", "cells"]
        .iter()
        .flat_map(|list| value[*list].as_array().into_iter().flatten())
        .filter(|e| {
            let s = e["status"].as_str().unwrap_or("fail");
            !PASSED.contains(&s) && s != "skipped"
        })
        .collect()
}

/// Close the report: finished time, report.md, last.json. Returns whether it passed.
fn finish(report: &mut Report, cut: Option<String>) -> Result<bool> {
    // The worktree must be the one the run started on.
    let head =
        git(&report.root, &["rev-parse", "HEAD"]).unwrap_or_else(|e| format!("unreadable ({e:#})"));
    let status = git(
        &report.root,
        &["status", "--porcelain", "--ignore-submodules=none"],
    )
    .unwrap_or_else(|e| format!("unreadable ({e:#})"));
    if head != report.head || status != report.status {
        let detail = if head != report.head {
            format!("HEAD moved from {} to {head} during the run", report.head)
        } else {
            "`git status` changed during the run (files were edited, staged or added)".to_owned()
        };
        report.push(
            "steps",
            json!({ "name": "worktree unchanged", "status": "fail",
                    "detail": format!("{detail}; the products and cells may not be of the commit the report names. \
                                       Run the gate again in a worktree nothing else uses") }),
        )?;
    }
    report.value["finished"] = json!(utc_now());
    report.value["cut"] = json!(cut);
    let failed = not_passed(&report.value).len();
    let passed = failed == 0 && cut.is_none();
    report.value["passed"] = json!(passed);
    report.save()?;
    fs::write(report.dir.join("report.md"), markdown(&report.value))?;
    let last = json!({
        "report": report.value["id"],
        "dir": report.dir,
        "commit": report.value["commit"],
        "level": report.value["level"],
        "finished": report.value["finished"],
        "passed": passed,
        "failed": failed,
        "cut": cut,
    });
    let path = last_path()?;
    fs::write(&path, serde_json::to_vec_pretty(&last)?)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(passed)
}

fn markdown(value: &Value) -> String {
    let mut md = format!(
        "# Gate report {}\n\n- level: {}, kind: {}{}\n- commit: {}{}\n- started {}, finished {}\n- result: {}\n",
        value["id"].as_str().unwrap_or_default(),
        value["level"].as_str().unwrap_or_default(),
        value["kind"].as_str().unwrap_or_default(),
        value["kind_reason"]
            .as_str()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default(),
        value["commit"].as_str().unwrap_or_default(),
        if value["dirty"].as_bool() == Some(true) {
            " (dirty tree)"
        } else {
            ""
        },
        value["started"].as_str().unwrap_or_default(),
        value["finished"].as_str().unwrap_or_default(),
        if value["passed"].as_bool() == Some(true) {
            "pass"
        } else {
            "NOT PASSED"
        },
    );
    if let Some(cut) = value["cut"].as_str() {
        md.push_str(&format!(
            "- the time limit cut the run at {cut}; that distro goes first next time\n"
        ));
    }
    let row = |e: &Value, what: String| {
        format!(
            "| {} | {} | {} |\n",
            what,
            e["status"].as_str().unwrap_or_default(),
            e["detail"]
                .as_str()
                .or(e["evidence"].as_str())
                .unwrap_or_default()
                .lines()
                .next()
                .unwrap_or_default()
        )
    };
    md.push_str("\n## Steps\n\n| step | status | detail |\n|---|---|---|\n");
    for e in value["steps"].as_array().into_iter().flatten() {
        md.push_str(&row(e, e["name"].as_str().unwrap_or_default().to_owned()));
    }
    md.push_str("\n## Products\n\n| product | status | detail |\n|---|---|---|\n");
    for e in value["products"].as_array().into_iter().flatten() {
        md.push_str(&row(
            e,
            format!(
                "{} {}",
                e["distro"].as_str().unwrap_or_default(),
                e["product"].as_str().unwrap_or_default()
            ),
        ));
    }
    md.push_str("\n## Cells\n\n| cell | status | evidence or detail |\n|---|---|---|\n");
    for e in value["cells"].as_array().into_iter().flatten() {
        md.push_str(&row(
            e,
            e["rerun"]
                .as_str()
                .unwrap_or_default()
                .replace("cargo xtask test ", ""),
        ));
    }
    md.push_str("\n## Facts\n\n");
    for (k, v) in value["facts"].as_object().into_iter().flatten() {
        md.push_str(&format!("- {k}: {}\n", v.as_str().unwrap_or_default()));
    }
    if let Some(overrides) = value["overrides"].as_array().filter(|o| !o.is_empty()) {
        md.push_str("\n## Overrides\n\n");
        for o in overrides {
            md.push_str(&format!(
                "- {}: {}\n",
                o["what"].as_str().unwrap_or_default(),
                o["detail"].as_str().unwrap_or_default()
            ));
        }
    }
    md
}

fn print_summary(value: &Value) {
    let bad = not_passed(value);
    println!(
        "gate {} on {}: {}",
        value["level"].as_str().unwrap_or_default(),
        value["commit"].as_str().unwrap_or_default(),
        if bad.is_empty() && value["cut"].is_null() {
            "pass".to_owned()
        } else {
            format!("{} not passed", bad.len())
        }
    );
    for e in bad {
        let what = e["name"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| e["rerun"].as_str().map(str::to_owned))
            .unwrap_or_else(|| {
                format!(
                    "build {} {}",
                    e["product"].as_str().unwrap_or_default(),
                    e["distro"].as_str().unwrap_or_default()
                )
            });
        println!("  {:<8} {what}", e["status"].as_str().unwrap_or_default());
        if let Some(detail) = e["detail"].as_str().or(e["evidence"].as_str()) {
            println!("           {}", detail.lines().next().unwrap_or_default());
        }
        if let Some(log) = e["log"].as_str() {
            println!("           log: {log}");
        }
    }
}

/// A desktop notification when a session is present; nothing otherwise.
fn notify(text: &str, dir: &Path) {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
        || which::which("notify-send").is_err()
    {
        return;
    }
    let _ = Command::new("notify-send")
        .args([
            "--app-name=levitate-gate",
            text,
            &format!("{}", dir.join("report.md").display()),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Keep the newest reports, and every report a ledger entry names.
fn prune_reports(root: &Path) -> Result<()> {
    let mut named = BTreeSet::new();
    if let Ok(entries) = fs::read_dir(root.join(LEDGER).join("gate")) {
        for entry in entries.flatten() {
            if let Ok(bytes) = fs::read(entry.path())
                && let Ok(v) = serde_json::from_slice::<Value>(&bytes)
                && let Some(id) = v["report"].as_str()
            {
                named.insert(id.to_owned());
            }
        }
    }
    for id in report_ids()?.into_iter().skip(KEEP_REPORTS) {
        if !named.contains(&id) {
            let dir = reports_dir()?.join(&id);
            fs::remove_dir_all(&dir)
                .with_context(|| format!("removing the old report {}", dir.display()))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// The kind: full or relock

/// Paths under the superproject whose change makes a release `full`.
fn kernel_and_desktop_changes(root: &Path, distro: &str, since: &str) -> Result<Vec<String>> {
    let mut changed = Vec::new();
    git(root, &["cat-file", "-e", &format!("{since}^{{commit}}")]).map_err(|_| {
        anyhow::anyhow!("the commit {since} is not in this checkout; run git fetch")
    })?;
    let kconfig = [
        format!("distro/variants/{distro}/kconfig"),
        "distro/variants/_shared/kconfig".to_owned(),
    ];
    for path in &kconfig {
        if !git(root, &["diff", "--name-only", since, "HEAD", "--", path])?.is_empty() {
            changed.push(format!("{path} (kernel configuration)"));
        }
    }
    let kernel_line = |text: &str| {
        text.lines()
            .find(|l| l.trim_start().starts_with("kernel_line"))
            .map(|l| l.trim().to_owned())
    };
    let toml_path = format!("distro/variants/{distro}/distro.toml");
    let old = git(root, &["show", &format!("{since}:{toml_path}")]).unwrap_or_default();
    let new = git(root, &["show", &format!("HEAD:{toml_path}")])?;
    if kernel_line(&old) != kernel_line(&new) {
        changed.push(format!("{toml_path} kernel_line"));
    }
    let pin = |rev: &str, path: &str| -> Result<String> {
        Ok(git(root, &["ls-tree", rev, path])?
            .split_whitespace()
            .nth(2)
            .unwrap_or_default()
            .to_owned())
    };
    for sub in [
        "tools/tui",
        "tools/recpart",
        "tools/recstrap",
        "tools/reclogin",
        "tools/gui",
    ] {
        if pin(since, sub)? != pin("HEAD", sub)? {
            changed.push(format!("{sub} (installer and desktop apps)"));
        }
    }
    // Inside a submodule: what changed between its two pinned commits.
    let mut inside = |sub: &str, paths: Vec<String>| -> Result<()> {
        let (old, new) = (pin(since, sub)?, pin("HEAD", sub)?);
        if old == new {
            return Ok(());
        }
        let mut args = vec![
            "diff".to_owned(),
            "--name-only".to_owned(),
            old.clone(),
            new.clone(),
            "--".to_owned(),
        ];
        args.extend(paths);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        match git(&root.join(sub), &args) {
            Ok(list) => changed.extend(list.lines().map(|l| format!("{sub}/{l}"))),
            Err(_) => changed.push(format!("{sub} ({old} is not in the submodule; fetch it)")),
        }
        Ok(())
    };
    inside(
        "distro/builder",
        vec![
            "os-recipes/kernel".into(),
            "os-recipes/desktop-apps.rhai".into(),
            ":(glob)os-recipes/sources/*desktop-lock.rhai".into(),
        ],
    )?;
    let variant = distro_contract::load(root, distro)?;
    let recipe_paths: Vec<String> = variant
        .contract
        .desktop
        .recipes
        .iter()
        .flat_map(|name| [format!("{name}.rhai"), format!("{name}.pins")])
        .collect();
    inside("recipes", recipe_paths)?;
    Ok(changed)
}

fn decide_kind(root: &Path, run: &RunArgs, distros: &[String], report: &mut Report) -> Result<()> {
    if run.kind != "relock" {
        return Ok(());
    }
    let mut reasons = Vec::new();
    for distro in distros {
        let os = distro_contract::load(root, distro)?.contract.identity.os_id;
        let channel = crate::tasks::release::current_channel(&os)
            .with_context(|| format!("reading the published channel of {os}"))?;
        let since = channel.as_ref().and_then(|c| {
            c.manifest["verification"]["commit"]
                .as_str()
                .map(str::to_owned)
        });
        match since {
            None => reasons.push(format!(
                "{os}'s published release has no verification block, so this release is full"
            )),
            Some(commit) => match kernel_and_desktop_changes(root, distro, &commit) {
                Ok(changed) if changed.is_empty() => {}
                Ok(changed) => reasons.push(format!(
                    "{distro}: changed since {commit}: {}",
                    changed.join(", ")
                )),
                Err(e) => reasons.push(format!("{distro}: {e:#}")),
            },
        }
    }
    if reasons.is_empty() {
        report.value["kind_reason"] =
            json!("nothing changed in the kernel, installer or desktop inputs");
    } else if let Some(reason) = &run.force_kind {
        eprintln!("[warn] --kind relock forced: {}", reasons.join("; "));
        report.value["kind_reason"] = json!(format!("forced: {reason}"));
        report.value["overrides"]
            .as_array_mut()
            .expect("array")
            .push(json!({ "what": "--force-kind", "detail": format!("{reason}; facts: {}", reasons.join("; ")) }));
    } else {
        eprintln!("[info] running as full, not relock: {}", reasons.join("; "));
        report.value["kind"] = json!("full");
        report.value["kind_reason"] = json!(format!("relock asked; {}", reasons.join("; ")));
    }
    report.save()
}

// ---------------------------------------------------------------------------------------
// gate status

fn status() -> Result<()> {
    let ids = report_ids()?;
    let Some(id) = ids.first() else {
        println!("no gate report yet; run cargo xtask gate run");
        return Ok(());
    };
    let value = read_report(id)?;
    println!("newest report: {}", reports_dir()?.join(id).display());
    if value["finished"].is_null() {
        println!("(still running, or stopped before its end)");
    }
    print_summary(&value);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Part 4: the publish check

fn find_iso(dir: &Path) -> Result<PathBuf> {
    let mut isos = fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "iso"));
    let iso = isos
        .next()
        .with_context(|| format!("no .iso in {}", dir.display()))?;
    ensure!(
        isos.next().is_none(),
        "more than one .iso in {}",
        dir.display()
    );
    Ok(iso)
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// The passing release product of `distro` in a report.
fn release_product<'a>(report: &'a Value, distro: &str) -> Option<&'a Value> {
    report["products"]
        .as_array()?
        .iter()
        .find(|p| p["distro"] == distro && p["product"] == "release" && p["status"] == "pass")
}

/// Whether the hardware records a release needs are present and valid, or
/// which required machines have no record at all.
enum HardwareStatus {
    Complete,
    Missing(Vec<String>),
}

/// `release publish`'s first step. Returns the folder to publish and the
/// `verification` block for the signed release.json. `allow_missing_hardware`
/// waives only absent hardware records; a missing or failing gate report and
/// an invalid hardware record still refuse.
pub fn publish_check(
    root: &Path,
    distro: &str,
    dir: Option<&Path>,
    allow_missing_hardware: Option<&str>,
) -> Result<(Option<PathBuf>, Value, Value)> {
    if let Some(reason) = allow_missing_hardware {
        ensure!(
            !reason.trim().is_empty(),
            "--allow-missing-hardware needs a reason; it is published in release.json"
        );
    }
    // Never read a report a run is still writing.
    let _lock = lock(false)?;
    let rerun = format!("cargo xtask gate run --level release {distro}");
    let override_hint = "(or pass --allow-missing-hardware \"<reason>\", which release.json records)";
    let ran = |v: &Value| {
        v["level"] == "release"
            && v["distros"]
                .as_array()
                .is_some_and(|d| d.iter().any(|x| x == distro))
    };
    let reports: Vec<(String, Value)> = report_ids()?
        .into_iter()
        .filter_map(|id| read_report(&id).ok().map(|v| (id, v)))
        .filter(|(_, v)| ran(v))
        .collect();

    let (id, report) = match dir {
        Some(dir) => {
            let sha = sha256_file(&find_iso(dir)?)?;
            reports
                .into_iter()
                .find(|(_, v)| {
                    release_product(v, distro)
                        .is_some_and(|p| p["iso_sha256"].as_str() == Some(sha.as_str()))
                })
                .with_context(|| {
                    format!(
                        "No release-level gate report covers this ISO (sha256 {sha}). Run `{rerun}` on a clean \
                         tree, then publish {override_hint}."
                    )
                })?
        }
        // The newest release-level report that ran this distro decides.
        None => reports.into_iter().next().with_context(|| {
            format!(
                "No release-level gate report ran {distro}. Run `{rerun}` on a clean tree, then publish \
                 {override_hint}."
            )
        })?,
    };
    eprintln!(
        "[info] gate report {id}: commit {}, started {}, finished {}",
        report["commit"].as_str().unwrap_or("?"),
        report["started"].as_str().unwrap_or("?"),
        report["finished"].as_str().unwrap_or("not finished")
    );
    let refuse = |why: String| {
        anyhow::anyhow!(
            "Report {id} cannot be published: {why}. Run `{rerun}` again {override_hint}."
        )
    };
    // The matrix at the report's commit, not this checkout's: that is what the run built and
    // ran, and its cell lines are the ones the report records.
    let commit = report["commit"]
        .as_str()
        .context("the report names no commit")?
        .to_owned();
    let matrix = load_matrix_at(root, &commit).map_err(|e| refuse(format!("{e:#}")))?;
    report_passed(distro, &report, &matrix).map_err(|e| refuse(format!("{e:#}")))?;
    // The report's word for each cell is checked against the record of the run it names.
    for cell in matrix.level("release")?.cells.iter().filter(|c| c.runs_on(distro)) {
        let run = report["cells"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["distro"] == distro && c["line"].as_u64() == Some(cell.line as u64))
            .and_then(|c| c["run"].as_str());
        passing_run(cell, run).map_err(|e| refuse(format!("{}: {e:#}", cell.label())))?;
    }

    let product = release_product(&report, distro).expect("report_passed checked it");
    let release_dir = match dir {
        Some(dir) => dir.to_path_buf(),
        None => {
            let release_dir = PathBuf::from(product["release_dir"].as_str().unwrap_or_default());
            ensure!(
                release_dir.is_dir(),
                "The release folder of report {id} ({}) was removed by run retention; run `{rerun}` again.",
                release_dir.display()
            );
            let sha = sha256_file(&find_iso(&release_dir)?)?;
            ensure!(
                product["iso_sha256"].as_str() == Some(sha.as_str()),
                "The ISO in {} changed after report {id} checked it (sha256 {sha}, the report has {}); run `{rerun}` again.",
                release_dir.display(),
                product["iso_sha256"].as_str().unwrap_or("?")
            );
            release_dir
        }
    };

    // AcornOS publishes AcornOCI with it: the archive in the release folder
    // must be the one this report's container product built and recorded.
    if distro == "acorn" {
        let container = report["products"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|p| {
                p["distro"] == distro
                    && p["product"] == ProductId::Container.name()
                    && p["status"] == "pass"
            })
            .context("the report has no passing container product for acorn")?;
        let expected = container["container_digest"]
            .as_str()
            .context("the container product entry has no container_digest")?;
        let archive = crate::tasks::release::verify_container_archive(&release_dir)?
            .with_context(|| {
                format!(
                    "the AcornOS release folder {} has no valid acornoci.oci.tar/acornoci.oci.tar.digest; \
                     copy them from the gate's container product run",
                    release_dir.display()
                )
            })?;
        ensure!(
            archive.digest == expected,
            "the AcornOCI archive in {} has manifest digest {}, but report {id}'s container product built {}; \
             copy the gate-built archive into the release folder and publish again",
            release_dir.display(),
            archive.digest,
            expected
        );
    }

    let manifest: Value = serde_json::from_slice(
        &fs::read(release_dir.join("release.json"))
            .with_context(|| format!("reading {}/release.json", release_dir.display()))?,
    )?;
    let source_commit = manifest["source"]["commit"].as_str().unwrap_or_default();
    ensure!(
        !source_commit.is_empty(),
        "The release in {} was built from an unknown commit (release.json has no source.commit); run `{rerun}` \
         {override_hint}.",
        release_dir.display()
    );
    // A reused release product: the report says what it was built from, and git says whether
    // only test code changed up to the commit the report checked.
    if source_commit != commit {
        ensure!(
            product["source_commit"].as_str() == Some(source_commit),
            "Report {id} checked commit {commit}, but this release was built from {source_commit}; run `{rerun}` on \
             that commit {override_hint}."
        );
        only_tests_changed(root, source_commit, &commit).map_err(|e| {
            anyhow::anyhow!(
                "Report {id} checked commit {commit} with a release built from {source_commit}, and that does not \
                 hold: {e:#}. Run `{rerun}` again {override_hint}."
            )
        })?;
    }
    // The test products may be reused as well; the cells ran on them.
    for entry in report["products"].as_array().into_iter().flatten().filter(|p| p["distro"] == distro) {
        let built = entry["source_commit"].as_str();
        if built.is_some() || entry["reused"] == true {
            only_tests_changed(root, built.unwrap_or_default(), &commit).map_err(|e| {
                refuse(format!(
                    "its product {} was not built from the code it checked: {e:#}",
                    entry["product"].as_str().unwrap_or("?")
                ))
            })?;
        }
    }
    let version = manifest["version"]
        .as_str()
        .context("release.json has no version")?
        .to_owned();
    let kind = report["kind"].as_str().unwrap_or("full").to_owned();
    // The matrix at the report's commit carries the [hardware] rule, validated by
    // load_matrix_at.
    let hardware = hardware_check(root, distro, &version, &kind)?;

    // `commit` is what the release was built from: the commit publish tags, and the one
    // `decide_kind` compares the next release's kernel and desktop inputs with. `tested_commit`
    // is there only when the gate ran later test code against the same build.
    let mut verification =
        json!({ "gate": "pass", "kind": kind, "report": id, "commit": source_commit });
    if source_commit != commit {
        verification["tested_commit"] = json!(commit);
    }
    if let HardwareStatus::Missing(machines) = hardware {
        let Some(reason) = allow_missing_hardware else {
            let variant = distro_contract::load(root, distro)?;
            let os = &variant.contract.identity.os_id;
            let name = &variant.contract.identity.os_name;
            bail!(
                "No hardware record for {name} {version} on {}; fill {CHECKLIST} on it and run `cargo xtask gate \
                 record-hardware {os} {version} <machine> <checklist> <collector report>`, or pass \
                 --allow-missing-hardware \"<reason>\" (the signed manifest and notes must say hardware is \
                 unverified)",
                machines.join(", ")
            );
        };
        eprintln!(
            "[warn] publishing with missing hardware records ({}) because of --allow-missing-hardware: {reason}",
            machines.join(", ")
        );
        verification["hardware"] = json!({
            "records": "missing",
            "reason": reason,
            "machines": machines,
        });
    }
    let files = product["files"].clone();
    Ok((Some(release_dir), verification, files))
}

/// Whether a report passed everything the release level asks of `distro`: why not, if not.
/// `matrix` is `testing/gate.toml` at the report's commit.
fn report_passed(distro: &str, report: &Value, matrix: &Matrix) -> Result<()> {
    ensure!(
        !report["finished"].is_null(),
        "it is not finished (the run is going on, or stopped before its end)"
    );
    ensure!(
        report["cut"].as_str() != Some(distro),
        "its time limit cut {distro} short"
    );
    ensure!(
        report["dirty"] == false,
        "it was made from a tree with uncommitted changes"
    );
    for step in report["steps"].as_array().into_iter().flatten() {
        let name = step["name"].as_str().unwrap_or("?");
        let status = step["status"].as_str().unwrap_or("fail");
        let allowed = status == "pass" || (status == "skipped" && ALLOWED_SKIPS.contains(&name));
        ensure!(
            allowed,
            "the step '{name}' is {status}: {}",
            first_line(step["detail"].as_str().unwrap_or("no detail"))
        );
    }
    let level = matrix.level("release")?;
    let products: Vec<&Value> = report["products"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["distro"] == distro)
        .collect();
    let wanted_products = level.products_for(distro);
    for wanted in &wanted_products {
        let entry = products.iter().find(|p| p["product"] == wanted.name());
        let status = entry
            .and_then(|p| p["status"].as_str())
            .unwrap_or("missing");
        ensure!(
            status == "pass",
            "the product {} of {distro} is {status}{}",
            wanted.name(),
            entry
                .and_then(|p| p["detail"].as_str())
                .map(|d| format!(": {}", first_line(d)))
                .unwrap_or_default()
        );
    }
    let key = |line: u64, scenario: &str, mode: &str, flavour: &str, driver: &str| {
        format!("line {line}: {scenario} ({mode}, {flavour}, driver {driver})")
    };
    let mut expected: Vec<String> = level
        .cells
        .iter()
        .filter(|c| c.runs_on(distro))
        .map(|c| {
            key(
                c.line as u64,
                c.scenario.key(),
                &c.mode.to_string(),
                &c.flavour.to_string(),
                c.driver.as_str(),
            )
        })
        .collect();
    let cells: Vec<&Value> = report["cells"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| c["distro"] == distro)
        .collect();
    let mut actual: Vec<String> = cells
        .iter()
        .map(|c| {
            key(
                c["line"].as_u64().unwrap_or(0),
                c["scenario"].as_str().unwrap_or("?"),
                c["mode"].as_str().unwrap_or("?"),
                c["flavour"].as_str().unwrap_or("?"),
                c["driver"].as_str().unwrap_or("?"),
            )
        })
        .collect();
    expected.sort();
    actual.sort();
    if expected != actual {
        let missing: Vec<&String> = expected.iter().filter(|e| !actual.contains(e)).collect();
        let extra: Vec<&String> = actual.iter().filter(|a| !expected.contains(a)).collect();
        bail!(
            "its cells of {distro} are not the release level of {MATRIX} at the report's commit; not run: [{}]; not in the \
             matrix: [{}]",
            missing
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("; "),
            extra
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        );
    }
    for cell in cells {
        let status = cell["status"].as_str().unwrap_or("fail");
        ensure!(
            PASSED.contains(&status),
            "{} ({}, {}) is {status}: {}; rerun it with `{}`",
            cell["scenario"].as_str().unwrap_or("?"),
            cell["mode"].as_str().unwrap_or("?"),
            cell["flavour"].as_str().unwrap_or("?"),
            first_line(
                cell["detail"]
                    .as_str()
                    .or(cell["evidence"].as_str())
                    .unwrap_or("no detail")
            ),
            cell["rerun"].as_str().unwrap_or("cargo xtask test"),
        );
    }
    ensure!(
        release_product(report, distro).is_some(),
        "it has no passing release product of {distro}"
    );
    Ok(())
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Machines {
    machine: Vec<Machine>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Machine {
    id: String,
    #[serde(default)]
    description: String,
    required_for: Vec<String>,
}

fn required_machines(root: &Path, distro: &str) -> Result<Vec<Machine>> {
    let path = root.join(MACHINES);
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let machines: Machines =
        toml::from_str(&text).with_context(|| format!("parsing {MACHINES}"))?;
    Ok(machines
        .machine
        .into_iter()
        .filter(|m| m.required_for.iter().any(|d| d == distro))
        .collect())
}

/// A checklist's result lines: (section, result, text). `result` is "" for an unfilled line.
fn checklist_lines(text: &str) -> Vec<(String, String, String)> {
    let mut section = String::new();
    let mut lines = Vec::new();
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            section = heading.trim().to_owned();
            continue;
        }
        let Some(rest) = line.trim_start().strip_prefix("- [") else {
            continue;
        };
        let Some((result, text)) = rest.split_once(']') else {
            continue;
        };
        lines.push((
            section.clone(),
            result.trim().to_owned(),
            text.trim().to_owned(),
        ));
    }
    lines
}

fn ledger_dir(root: &Path, os: &str, version: &str) -> PathBuf {
    root.join(LEDGER)
        .join("hardware")
        .join(format!("{os}-{version}"))
}

/// The hardware rule of `testing/gate.toml` `[hardware]` for a release of this kind.
fn hardware_check(root: &Path, distro: &str, version: &str, kind: &str) -> Result<HardwareStatus> {
    let variant = distro_contract::load(root, distro)?;
    let os = variant.contract.identity.os_id.clone();
    let name = variant.contract.identity.os_name.clone();
    let machines = required_machines(root, distro)?;
    ensure!(
        !machines.is_empty(),
        "{MACHINES} marks no machine required for {distro}; add one"
    );
    let dir = ledger_dir(root, &os, version);
    let fill = format!(
        "fill {CHECKLIST} on it and run `cargo xtask gate record-hardware {os} {version} <machine> <checklist> <collector report>`"
    );
    let entry = |m: &Machine| fs::read_to_string(dir.join(format!("{}.md", m.id))).ok();
    if kind == "relock" {
        let mut any_file = false;
        let mut ok = false;
        for m in &machines {
            if let Some(text) = entry(m) {
                any_file = true;
                let lines: Vec<_> = checklist_lines(&text)
                    .into_iter()
                    .filter(|(s, _, _)| s == RELOCK_SECTION)
                    .collect();
                if !lines.is_empty() && lines.iter().all(|(_, r, _)| r == "pass" || r == "n/a") {
                    ok = true;
                }
            }
        }
        if ok {
            return Ok(HardwareStatus::Complete);
        }
        if !any_file {
            return Ok(HardwareStatus::Missing(
                machines.iter().map(|m| m.id.clone()).collect(),
            ));
        }
        let ids: Vec<&str> = machines.iter().map(|m| m.id.as_str()).collect();
        bail!(
            "No hardware record for {name} {version} with the \"{RELOCK_SECTION}\" lines passed on any of {} (a relock \
             release needs one); {fill}, with --relock.",
            ids.join(", ")
        );
    }
    let mut missing = Vec::new();
    for machine in &machines {
        let Some(text) = entry(machine) else {
            missing.push(machine.id.clone());
            continue;
        };
        let lines = checklist_lines(&text);
        ensure!(
            !lines.is_empty(),
            "The hardware record of {name} {version} on {} has no checklist lines; {fill}.",
            machine.id
        );
        if let Some((_, result, line)) = lines.iter().find(|(_, r, _)| r != "pass" && r != "n/a") {
            let what = match result.as_str() {
                "fail" => "a failed line".to_owned(),
                "" => "a line without a result".to_owned(),
                other => format!("a line marked [{other}], which is not pass or n/a"),
            };
            bail!(
                "The hardware record of {name} {version} on {} has {what}: {line}. A full release needs every line \
                 [pass] or [n/a]; fix it and {fill}.",
                machine.id
            );
        }
    }
    if missing.is_empty() {
        Ok(HardwareStatus::Complete)
    } else {
        Ok(HardwareStatus::Missing(missing))
    }
}

// ---------------------------------------------------------------------------------------
// The ledger

fn record(id: &str) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let report = read_report(id)?;
    let gate_dir = root.join(LEDGER).join("gate");
    fs::create_dir_all(&gate_dir)?;
    let mut written = 0;
    for distro in distro_contract::distro_ids(&root) {
        let Some(product) = release_product(&report, &distro) else {
            continue;
        };
        let os = distro_contract::load(&root, &distro)?
            .contract
            .identity
            .os_id;
        let version = product["version"]
            .as_str()
            .context("the report's release product has no version")?;
        let cells: Vec<Value> = report["cells"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["distro"] == distro.as_str())
            .map(|c| json!({ "scenario": c["scenario"], "mode": c["mode"], "flavour": c["flavour"],
                             "driver": c["driver"], "status": c["status"], "evidence": c["evidence"] }))
            .collect();
        let summary = json!({
            "report": id,
            "level": report["level"],
            "kind": report["kind"],
            "commit": report["commit"],
            // What the ISO was built from; another commit than `commit` when it was reused.
            "source_commit": product["source_commit"],
            "dirty": report["dirty"],
            "finished": report["finished"],
            "passed": report["passed"],
            "iso_sha256": product["iso_sha256"],
            "release_serial": product["release_serial"],
            "cells": cells,
            "facts": report["facts"],
            "overrides": report["overrides"],
        });
        let path = gate_dir.join(format!("{os}-{version}.json"));
        let mut bytes = serde_json::to_vec_pretty(&summary)?;
        bytes.push(b'\n');
        fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
        println!("wrote {}; commit it with the release", path.display());
        written += 1;
    }
    ensure!(
        written > 0,
        "report {id} passed no release product; nothing to record"
    );
    Ok(())
}

fn record_hardware(args: &[String], relock: bool) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let (os, version, machine, checklist, collector) = (
        &args[0],
        &args[1],
        &args[2],
        Path::new(&args[3]),
        Path::new(&args[4]),
    );
    let distro = distro_contract::distro_ids(&root)
        .into_iter()
        .find(|d| distro_contract::load(&root, d).is_ok_and(|v| v.contract.identity.os_id == *os))
        .with_context(|| format!("'{os}' is no distro's os id (levitateos, acornos, emberos, bloodloss)"))?;
    let machines = required_machines(&root, &distro)?;
    ensure!(
        machines.iter().any(|m| m.id == *machine),
        "'{machine}' is not a machine {MACHINES} marks required for {distro} ({}); add it there first",
        machines
            .iter()
            .map(|m| format!("{} {}", m.id, m.description))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let text = fs::read_to_string(checklist)
        .with_context(|| format!("reading {}", checklist.display()))?;
    let lines = checklist_lines(&text);
    ensure!(
        !lines.is_empty(),
        "{} has no checklist lines (\"- [pass] …\"); start from {CHECKLIST}",
        checklist.display()
    );
    let considered: Vec<_> = lines
        .iter()
        .filter(|(s, _, _)| !relock || s == RELOCK_SECTION)
        .collect();
    ensure!(
        !considered.is_empty(),
        "{} has no \"{RELOCK_SECTION}\" section; start from {CHECKLIST}",
        checklist.display()
    );
    let unfilled: Vec<&str> = considered
        .iter()
        .filter(|(_, r, _)| !matches!(r.as_str(), "pass" | "fail" | "n/a"))
        .map(|(_, _, t)| t.as_str())
        .collect();
    ensure!(
        unfilled.is_empty(),
        "{} lines have no result ([pass], [fail] or [n/a] with a note):\n  {}",
        unfilled.len(),
        unfilled.join("\n  ")
    );
    ensure!(
        collector.is_file(),
        "{} is not a file; run testing/hardware/collect.sh on the machine",
        collector.display()
    );
    let dir = ledger_dir(&root, os, version);
    fs::create_dir_all(&dir)?;
    let mut body = text.clone();
    if relock {
        body = format!("<!-- relock: only the \"{RELOCK_SECTION}\" lines were checked -->\n{body}");
    }
    fs::write(dir.join(format!("{machine}.md")), body)?;
    fs::copy(collector, dir.join(format!("{machine}.collect.txt")))?;
    let failed = considered.iter().filter(|(_, r, _)| r == "fail").count();
    println!(
        "recorded {machine} for {os} {version} in {} ({} lines, {failed} failed); commit it with the release",
        dir.display(),
        considered.len()
    );
    Ok(())
}

// ---------------------------------------------------------------------------------------
// The timers

fn units_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir).join("systemd/user"));
    }
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config/systemd/user"))
}

fn systemctl(args: &[&str]) -> Result<()> {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .status()
        .context("running systemctl --user")?;
    ensure!(
        status.success(),
        "systemctl --user {} failed ({status})",
        args.join(" ")
    );
    Ok(())
}

fn timer_install() -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let worktree = home.join(GATE_WORKTREE);
    if !worktree.exists() {
        git(&root, &["fetch", "origin"])?;
        let branch = default_branch(&root)?;
        let path = worktree.to_string_lossy().into_owned();
        git(&root, &["worktree", "add", "--detach", &path, &branch])?;
        eprintln!(
            "[info] created the gate worktree {} (detached at {branch})",
            worktree.display()
        );
    }
    let env_file = home.join(ENV_FILE);
    if env_file.exists() {
        eprintln!("[info] keeping {}", env_file.display());
    } else {
        write_env_file(&env_file)?;
    }
    let cargo =
        which::which("cargo").context("cargo is not on PATH; the timers run cargo xtask")?;
    let path = std::env::var("PATH").unwrap_or_default();
    let dir = units_dir()?;
    fs::create_dir_all(&dir)?;
    for (name, calendar, args) in TIMERS {
        let service = format!(
            "[Unit]\n\
             Description=LevitateOS local gate ({name}); docs/production-readiness-designs/21-testing-and-ci.md\n\n\
             [Service]\n\
             Type=oneshot\n\
             WorkingDirectory={wt}\n\
             Environment=PATH={path}\n\
             EnvironmentFile=%h/{ENV_FILE}\n\
             ExecStart={cargo} xtask gate run {args} --scheduled\n\
             TimeoutStartSec=infinity\n",
            wt = worktree.display(),
            cargo = cargo.display(),
        );
        let timer = format!(
            "[Unit]\nDescription=Run the LevitateOS gate ({name})\n\n[Timer]\nOnCalendar={calendar}\nPersistent=true\n\n\
             [Install]\nWantedBy=timers.target\n"
        );
        fs::write(dir.join(format!("{name}.service")), service)?;
        fs::write(dir.join(format!("{name}.timer")), timer)?;
    }
    systemctl(&["daemon-reload"])?;
    for (name, _, _) in TIMERS {
        systemctl(&["enable", "--now", &format!("{name}.timer")])?;
    }
    println!(
        "installed {} in {}; see `systemctl --user list-timers 'levitate-gate*'` and `journalctl --user -u levitate-gate`",
        TIMERS
            .iter()
            .map(|(n, _, _)| format!("{n}.timer"))
            .collect::<Vec<_>>()
            .join(" and "),
        dir.display()
    );
    Ok(())
}

/// The timers' environment file, from this shell's Recipe e2e variables. A variable this
/// shell lacks is written as a comment to fill in: the gate's Recipe step fails and names this
/// file until it is set.
fn write_env_file(path: &Path) -> Result<()> {
    let mut text = String::from(
        "# The local gate's environment for its systemd timers (cargo xtask gate timer install).\n\
         # Recipe's e2e step needs RECIPE_GINUX, RECIPE_IMAGE and RECIPE_IMAGE_LAYOUT: the values\n\
         # `recipe runtime stage` gives (docs/recipe-local-validation.md).\n",
    );
    let mut unset = Vec::new();
    for name in RECIPE_ENV.iter().chain(RECIPE_ENV_OPTIONAL) {
        match std::env::var(name) {
            Ok(value) if !value.is_empty() => text.push_str(&format!("{name}={value}\n")),
            _ => {
                text.push_str(&format!("# {name}=\n"));
                if RECIPE_ENV.contains(name) {
                    unset.push(*name);
                }
            }
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    if unset.is_empty() {
        eprintln!(
            "[info] wrote {} from this shell's Recipe variables",
            path.display()
        );
    } else {
        eprintln!(
            "[warn] wrote {}; {} are not set in this shell, so Recipe's e2e step fails until you fill them in there",
            path.display(),
            unset.join(", ")
        );
    }
    Ok(())
}

/// origin's default branch, as `origin/<name>` (the superproject's is master).
fn default_branch(root: &Path) -> Result<String> {
    if let Ok(name) = git(
        root,
        &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"],
    ) && !name.is_empty()
    {
        return Ok(name);
    }
    let listing = git(root, &["ls-remote", "--symref", "origin", "HEAD"])?;
    listing
        .lines()
        .find_map(|line| line.strip_prefix("ref: refs/heads/"))
        .and_then(|rest| rest.split_whitespace().next())
        .map(|name| format!("origin/{name}"))
        .context("origin names no default branch (git ls-remote --symref origin HEAD)")
}

/// `--scheduled`, with the lock held: bring the gate worktree to origin's default branch and
/// run the gate of that commit (`cargo run`, so its own gate code runs), which takes over the
/// held lock through its descriptor.
fn scheduled_update(root: &Path, args: &[String], lock: &Lock) -> Result<()> {
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?);
    let gate_tree = home.join(GATE_WORKTREE);
    let same = fs::canonicalize(root).ok() == fs::canonicalize(&gate_tree).ok();
    ensure!(
        same,
        "--scheduled fetches and checks out the gate worktree {}, and this checkout is {}; run the gate here without \
         --scheduled, or from that worktree (cargo xtask gate timer install creates it)",
        gate_tree.display(),
        root.display()
    );
    git(root, &["fetch", "origin"])?;
    let branch = default_branch(root)?;
    git(root, &["checkout", "--detach", &branch])?;
    git(root, &["submodule", "update", "--init", "--recursive"])?;
    eprintln!(
        "[info] the gate worktree is at {branch} ({})",
        git(root, &["rev-parse", "HEAD"])?
    );
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .args(["run", "-q", "-p", "levitate-xtask", "--", "gate", "run"])
        .args(args)
        .arg("--updated")
        .env(LOCK_FD_ENV, PASSED_LOCK_FD.to_string());
    // The child must hold this run's lock without taking it again. Its own descriptor keeps
    // FD_CLOEXEC (Rust's default); copy it to the fixed number, which dup2 leaves open across
    // exec, and name that number (docs/production-readiness-designs/
    // 14-ab-rollback-robustness.md, section 4). The fixed number is un-CLOEXEC across the
    // `cargo run` hop by design, so any long-lived descendant of that run could keep the lock
    // description open; the parent's description keeps the lock correct either way.
    let fd = lock.descriptor();
    use std::os::unix::process::CommandExt;
    // SAFETY: between fork and exec the closure only touches descriptors, and dup2/fcntl
    // report their failure through the error they return.
    unsafe {
        command.pre_exec(move || {
            if fd != PASSED_LOCK_FD && libc::dup2(fd, PASSED_LOCK_FD) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            // dup2 leaves the copy open across exec; when the lock already is descriptor 9 its
            // close-on-exec flag is cleared here instead (dup2(9, 9) is a no-op).
            let flags = libc::fcntl(PASSED_LOCK_FD, libc::F_GETFD);
            if flags < 0 || libc::fcntl(PASSED_LOCK_FD, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let status = command
        .status()
        .context("starting cargo run -p levitate-xtask")?;
    ensure!(
        status.success(),
        "the gate run of {branch} did not pass ({status})"
    );
    Ok(())
}

fn timer_remove() -> Result<()> {
    let dir = units_dir()?;
    for (name, _, _) in TIMERS {
        let timer = format!("{name}.timer");
        if dir.join(&timer).exists() {
            systemctl(&["disable", "--now", &timer])?;
        }
        for unit in [timer, format!("{name}.service")] {
            match fs::remove_file(dir.join(&unit)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e).with_context(|| format!("removing {unit}")),
            }
        }
    }
    systemctl(&["daemon-reload"])?;
    println!(
        "removed the gate timers; the worktree ~/{GATE_WORKTREE}, ~/{ENV_FILE} and the reports stay"
    );
    Ok(())
}
