//! The command line: clap types over the variants (discovered under
//! `distro/variants`) and the registry of products and scenarios
//! (`distro_contract::{ProductId, ScenarioId}`); nothing here lists either.

use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use clap::error::ErrorKind;
use clap::{Arg, ArgMatches, Args, Command, FromArgMatches, Parser, Subcommand};
use distro_contract::{ProductId, ScenarioId};
use std::ffi::OsStr;
use std::path::PathBuf;

/// A variant: a directory under `distro/variants` with a `distro.toml`,
/// loaded (and so validated) when the argument is parsed.
#[derive(Clone, Debug)]
pub struct Distro {
    id: String,
    os_name: String,
}

impl Distro {
    pub fn load(id: &str) -> anyhow::Result<Self> {
        let root = crate::util::repo::repo_root()?;
        let variant = distro_contract::load(&root, id)?;
        Ok(Self {
            id: variant.id,
            os_name: variant.contract.identity.os_name,
        })
    }

    /// Every variant.
    pub fn all() -> anyhow::Result<Vec<Self>> {
        distro_ids().iter().map(|id| Self::load(id)).collect()
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// The variant's display name (its contract's `identity.os_name`).
    pub fn name(&self) -> &str {
        &self.os_name
    }
}

/// The variant ids of this checkout (none outside one).
pub fn distro_ids() -> Vec<String> {
    crate::util::repo::repo_root()
        .map(|root| distro_contract::distro_ids(&root))
        .unwrap_or_default()
}

/// A name that lives as long as the process: clap's possible values need one.
fn leak(name: String) -> &'static str {
    Box::leak(name.into_boxed_str())
}

/// Parses a variant id into its loaded `Distro`; `--help` lists the ids.
#[derive(Clone)]
struct DistroParser;

impl TypedValueParser for DistroParser {
    type Value = Distro;

    fn parse_ref(
        &self,
        cmd: &Command,
        arg: Option<&Arg>,
        value: &OsStr,
    ) -> Result<Distro, clap::Error> {
        let id = PossibleValuesParser::new(self.possible_values().into_iter().flatten())
            .parse_ref(cmd, arg, value)?;
        Distro::load(&id)
            .map_err(|err| clap::Error::raw(ErrorKind::ValueValidation, format!("{err:#}\n")))
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            distro_ids()
                .into_iter()
                .map(|id| PossibleValue::new(leak(id))),
        ))
    }
}

/// One of a fixed set of named values, each with its help line.
#[derive(Clone)]
struct Choices<T: Clone + Send + Sync + 'static>(fn() -> Vec<(&'static str, &'static str, T)>);

impl<T: Clone + Send + Sync + 'static> TypedValueParser for Choices<T> {
    type Value = T;

    fn parse_ref(&self, cmd: &Command, arg: Option<&Arg>, value: &OsStr) -> Result<T, clap::Error> {
        let name = PossibleValuesParser::new(self.possible_values().into_iter().flatten())
            .parse_ref(cmd, arg, value)?;
        (self.0)()
            .into_iter()
            .find(|(choice, _, _)| *choice == name)
            .map(|(_, _, value)| value)
            .ok_or_else(|| clap::Error::new(ErrorKind::InvalidValue).with_cmd(cmd))
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        Some(Box::new(
            (self.0)()
                .into_iter()
                .map(|(name, help, _)| PossibleValue::new(name).help(help)),
        ))
    }
}

/// What `cargo xtask test` runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestSelection {
    /// Every scenario `ScenarioId::in_test_all` takes, in order; each runs
    /// against the artifacts that exist.
    All,
    One(ScenarioId),
}

fn test_selections() -> Vec<(&'static str, &'static str, TestSelection)> {
    let left_out: Vec<&str> = ScenarioId::ALL
        .into_iter()
        .filter(|scenario| !scenario.in_test_all())
        .map(ScenarioId::key)
        .collect();
    let all = format!(
        "every scenario below but {}, in order, each on its own",
        left_out.join(" and ")
    );
    std::iter::once(("all", &*all.leak(), TestSelection::All))
        .chain(ScenarioId::ALL.into_iter().map(|scenario| {
            (
                scenario.key(),
                scenario.summary(),
                TestSelection::One(scenario),
            )
        }))
        .collect()
}

fn runnable_scenarios() -> Vec<(&'static str, &'static str, ScenarioId)> {
    ScenarioId::ALL
        .into_iter()
        .filter(|scenario| scenario.is_runnable())
        .map(|scenario| (scenario.key(), scenario.summary(), scenario))
        .collect()
}

fn release_products() -> Vec<(&'static str, &'static str, ProductId)> {
    ProductId::iso_products()
        .map(|product| (product.name(), product.title(), product))
        .collect()
}

fn after_help() -> String {
    format!(
        "Typical loop, for a distro (<distro>: {}):
  cargo xtask setup                       once: QEMU tools, firmware, SSH key
  cargo xtask build kernel <distro> --prebuilt
  cargo xtask build release <distro>      also writes the update release next to the ISO
  cargo xtask test all <distro>
  cargo xtask status <distro>
  cargo xtask progress [<distro>]         while an OS build runs: step, count, rate, ETA

Exit codes: 0 ok, 1 failed, 2 bad usage, 3 missing prerequisite (the message names the command that provides it).
Nothing waits for input unless it needs a terminal; without one it stops and names the command that works without it.",
        distro_ids().join(", ")
    )
}

/// The workspace front door for the LevitateOS family's variants: set up,
/// build, boot, test and check.
#[derive(Parser)]
#[command(name = "xtask", bin_name = "cargo xtask", after_help = after_help())]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: Cmd,
}

#[derive(Subcommand)]
pub enum Cmd {
    /// `release recipe` builds the standalone Recipe release (see `release recipe --help`);
    /// `release publish|refresh|status|resign|revoke` sign (through the installed
    /// levitate-release-key) and publish the system release that `build release <distro>`
    /// wrote next to its ISO, `release site` records it in the website's data file (see
    /// `release --help`).
    #[command(disable_help_flag = true)]
    Release {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// The local gate: `gate run` builds the products and runs the scenario matrix of
    /// testing/gate.toml and writes a report; `gate status`, `gate check`, `gate record`,
    /// `gate record-hardware` and `gate timer install|remove` (see `gate --help`). `release
    /// publish` publishes only what a release-level report passed.
    #[command(disable_help_flag = true)]
    Gate {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Pinned GitHub Actions: `pins actions` lists each workflow's `uses:` lines and what is
    /// not pinned by commit; `pins actions --update` resolves each tag to its commit (`gh api`)
    /// and rewrites the lines as `owner/repo@<sha> # tag`.
    #[command(disable_help_flag = true)]
    Pins {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Create the repo SSH key guests trust, then run doctor.
    Setup,

    /// Check tools, firmware, kernels and ISOs; print the command that fixes each gap.
    Doctor {
        /// Print the checks as JSON.
        #[arg(long)]
        json: bool,
        /// Only print the host packages that provide every host tool, for a dnf or apt host.
        #[arg(long, value_name = "dnf|apt")]
        packages: Option<String>,
    },

    /// Build a product ISO, a kernel, the rootfs source, or a product's EROFS images.
    ///
    /// Image builds (ISOs, erofs, container) refuse to start while something is not current: a
    /// recipe pinning an old prebuilt, uncommitted changes, a superproject or submodule that
    /// is not the tip of its remote, a locked RPM or apk package with a newer build, a recipe of
    /// the system that pins an older program than its maker's newest, or an open request in
    /// docs/requested.toml. A newer kernel stops nothing.
    ///
    /// On the development computer the command makes things current by itself: new package locks,
    /// the recipes' packages and programs, and our own prebuilts for this system (compiled on the build machine,
    /// published from here), committed and pushed. Then it builds the image on the build machine
    /// (.artifacts/infra-build) and waits for it. What cannot be made current stops the build and
    /// is named. `--plan` only says what it would do, `--here` builds on this computer.
    ///
    /// What is newest is asked at the start of every new image build. A failed build of the same
    /// commit keeps its packages for 12 hours, a gate run for 3 days. A HEAD at a tag is built as
    /// it was.
    Build {
        #[command(subcommand)]
        what: BuildCmd,
    },

    /// Kernel maintenance: publish a new product kernel.
    Kernel {
        #[command(subcommand)]
        what: KernelCmd,
    },

    /// Prebuilt programs of our own tools, the TUI binary and the Qt desktop apps: print a key, list the parts, compile one, or publish a build.
    Prebuilt {
        #[command(subcommand)]
        what: PrebuiltCmd,
    },

    /// Boot a scenario for interactive use (needs a terminal unless --no-shell).
    Run(RunArgs),

    /// The packages a variant takes from its distribution base.
    Base {
        #[command(subcommand)]
        what: BaseCmd,
    },

    /// The LevitateOS mirror of pinned files (GitHub release assets in LevitateOS/mirror):
    /// check it, upload what it lacks, or fill a tree's builder store from it.
    Mirror {
        #[command(subcommand)]
        what: MirrorCmd,
    },

    /// Run automated scenarios; results are cached per input (--force reruns).
    Test(TestArgs),

    /// Show which scenarios pass, fail, are stale or have not run.
    Status {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        /// Print the statuses as JSON.
        #[arg(long)]
        json: bool,
    },

    /// Show where a running OS build is: step, count, rate, ETA, finished steps (redraws every 2 s).
    Progress {
        /// Only this distro (default: every distro with a build state).
        #[arg(value_parser = DistroParser)]
        distro: Option<Distro>,
        /// Print one snapshot and exit.
        #[arg(long)]
        once: bool,
    },

    /// Remove a distro's scenario runs (their results and disks).
    Reset {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
    },

    /// Regenerate files derived from the Rust types and CLIs (schemas, TS declarations, tool help).
    Gen {
        /// Only report files that are out of date (exit 1 if any).
        #[arg(long)]
        check: bool,
    },

    /// Quick checks before committing: cargo check, generated files current, TypeScript typecheck.
    ///
    /// The JavaScript packages' typecheck, lint and format scripts are left out while the files
    /// they read are the same as when they last passed here, today.
    #[command(args_conflicts_with_subcommands = true)]
    Check {
        /// Run the JavaScript packages' scripts also when they passed for the same files.
        #[arg(long)]
        again: bool,
        /// Ask only for the prebuilts of this system (repeatable). Without it the ones every
        /// system shares must be current, and an old one of a single system is only a note.
        #[arg(long = "distro", value_name = "DISTRO", value_parser = DistroParser)]
        distros: Vec<Distro>,
        #[command(subcommand)]
        what: Option<CheckCmd>,
    },

    /// Run a terminal app from tools/tui/ in this terminal, or list them.
    ///
    /// `cargo xtask tui <APP> [ARGS]...` runs the app in this terminal (it needs one). First
    /// it installs the root JavaScript workspace and builds the Rust tools the app's manifest
    /// lists, which go first on PATH: these are the real tools, so disk-plan's apply really
    /// partitions. ARGS go to the app;
    /// `cargo xtask tui <APP> --help` prints its own flags and keys.
    ///
    /// To try an app's cases by hand without touching anything real, add `--stand-ins`: the
    /// app runs with its stand-in tools (its manifest's `inspect.path`), as headless runs do.
    /// `--story NAME` (or its number in `cargo xtask tui list <APP>`; implies `--stand-ins`)
    /// starts it with that story's arguments and environment, and you drive it. An app that
    /// is told which distro it runs on (as the install screen tells the docs)
    /// needs `--distro ID` or a story. These go before the app's own arguments; after a
    /// `--`, everything goes to the app.
    ///
    /// `cargo xtask tui list` lists the apps with what each is for, where it lives, the tools
    /// it runs, its pages and its stories; `cargo xtask tui list <APP>` lists that app's
    /// stories in detail: what each shows, how it starts, its keys and what they must show.
    ///
    /// Without a terminal, or without the real tools: `cargo xtask inspect <APP>` renders a
    /// screen headlessly with stand-in tools (`--story NAME` opens a story, `--input` types
    /// keys), and `cargo xtask check tui` runs every TUI check.
    ///
    /// Examples:
    ///   cargo xtask tui list
    ///   cargo xtask tui list <APP>
    ///   cargo xtask tui <APP> --help
    ///   cargo xtask tui <APP> --story 1
    ///   cargo xtask tui <APP> --distro <ID> --stand-ins
    #[command(
        verbatim_doc_comment,
        arg_required_else_help = true,
        disable_help_subcommand = true,
        override_usage = "cargo xtask tui <APP> [--stand-ins | --story NAME] [--distro ID] [ARGS]...\n       cargo xtask tui list [APP]"
    )]
    Tui {
        #[command(subcommand)]
        cmd: TuiCmd,
    },

    /// Render a terminal app headlessly (optionally typing keys) and write its screen.
    Inspect(InspectArgs),

    /// Run a command in a turn, one heavy job at a time on this computer; without a
    /// command, say who has the turn.
    ///
    /// The SSD stalls when several heavy jobs run at once, so `build`, `kernel publish`,
    /// `prebuilt build|get|publish|publish-runtime`, `test`, `gate run` and `release recipe`
    /// wait for their turn by themselves. `queue` puts any other command in the same line.
    /// The exit status is the command's. XTASK_NO_QUEUE=1 starts without waiting.
    /// `cargo queue` is the same command from a small program of its own, which does not
    /// compile the builder and every tool first.
    ///
    /// Examples:
    ///   cargo xtask queue
    ///   cargo xtask queue -- cargo build --release
    ///   cargo xtask queue --limit 30 -- ./long-check.sh
    #[command(verbatim_doc_comment)]
    Queue {
        /// End the command (SIGTERM to its process group, SIGKILL 10 s later, exit 124)
        /// this many minutes after its turn came.
        #[arg(long, value_name = "MINUTES", value_parser = levitate_queue::queue::parse_minutes)]
        limit: Option<std::time::Duration>,
        /// The command and its arguments, after `--`.
        #[arg(last = true, value_name = "COMMAND")]
        command: Vec<String>,
    },
}

#[derive(Subcommand)]
pub enum TuiCmd {
    /// List the apps under tools/tui/apps, or one app's stories in detail.
    List {
        /// An app: list its stories (what each shows, how it starts, its steps).
        app: Option<String>,
    },
    /// Any other name runs that app, with the rest of the line as its arguments.
    #[command(external_subcommand)]
    Run(Vec<String>),
}

#[derive(Subcommand)]
pub enum BaseCmd {
    /// Resolve the newest signed build of each base package (and, for Alpine, its dependencies) and write the lock.
    Lock {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        /// Only report packages with newer builds (exit 1 if any).
        #[arg(long)]
        check: bool,
    },
    /// Write out the install scripts of the locked base and desktop packages and check them
    /// against distro/package-scripts/<distro>.toml (exit 1 on a script nobody answered).
    Scripts {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
    },
    /// Share the base and desktop locks out among the group recipes in recipes/ and write their pins.
    Groups {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        /// Write nothing; fail if a pin block is stale, a group's dependencies
        /// are undeclared, or the base and groups differ from today's locks.
        #[arg(long)]
        check: bool,
    },
    /// Resolve the kernel build dependencies from Rocky 10 and write their lock.
    KernelDeps {
        /// Only report packages with newer builds (exit 1 if any).
        #[arg(long)]
        check: bool,
    },
    /// Resolve the Blood compiler's Rocky 10 build dependencies (clang) and write their lock.
    BloodDeps {
        /// Only report packages that differ from the lock (exit 1 if any).
        #[arg(long)]
        check: bool,
    },
}

#[derive(Subcommand)]
pub enum MirrorCmd {
    /// Ask the mirror for every pinned file (locks, pins, allowed SOURCES); exit 1 if one is missing.
    Check {
        /// The tree whose locks and pins to check (default: this checkout).
        #[arg(long)]
        repo: Option<PathBuf>,
        /// Also ask each pinned URL and report the ones upstream no longer serves.
        #[arg(long)]
        upstream: bool,
        /// Another mirror base (default: https://github.com/LevitateOS/mirror/releases/download).
        #[arg(long, value_name = "BASE")]
        mirror: Option<String>,
    },
    /// Upload every pinned file the mirror lacks, from the builder store, upstream or the release parts.
    Sync,
    /// Fill PATH/.artifacts/store/sha256 from the mirror with the files PATH's locks and pins name.
    Fetch {
        /// The tree to fill, e.g. a worktree of an old release's commit.
        #[arg(long)]
        repo: PathBuf,
        /// Another mirror base (default: https://github.com/LevitateOS/mirror/releases/download).
        #[arg(long, value_name = "BASE")]
        mirror: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum BuildCmd {
    /// A release product's ISO (one subcommand per release product).
    #[command(flatten)]
    Product(ProductBuild),
    /// The kernel: compiled from source, or downloaded with --prebuilt.
    Kernel(KernelArgs),
    /// Download (or refresh) the rootfs source that product builds start from.
    #[command(name = "rootfs-source")]
    RootfsSource {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        /// The desktop lock's packages instead: what the group recipes pin
        /// beyond the base, which fills the release medium's package cache.
        #[arg(long)]
        desktop: bool,
        /// Download it again even if it is present.
        #[arg(long)]
        refresh: bool,
    },
    /// Prepare a product and build its rootfs and overlay EROFS images (no ISO).
    Erofs {
        #[arg(value_parser = Choices(release_products))]
        product: ProductId,
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        #[arg(long, help = HERE_HELP)]
        here: bool,
        #[arg(long, help = PLAN_HELP)]
        plan: bool,
    },
    /// Build AcornOCI, the container system, from the AcornOS base (distro: acorn): an OCI image
    /// archive, acornoci.oci.tar, with no A/B and no boot.
    Container {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        /// Items waived on the owner's own word: `--without request:ID REASON`, `lock:NAME` or `pin:NAME`.
        #[arg(long, num_args = 2, value_names = ["ID", "REASON"], action = clap::ArgAction::Append)]
        without: Vec<String>,
        #[arg(long, help = HERE_HELP)]
        here: bool,
        #[arg(long, help = PLAN_HELP)]
        plan: bool,
    },
}

/// `cargo xtask build <product> <distro> [--exact] [--no-prebuilt]`: a subcommand per release
/// product.
pub struct ProductBuild {
    pub product: ProductId,
    pub distros: DistroSelection,
    /// `release build --exact`: reuse only what byte-identical Recipe and
    /// Ginux built.
    pub exact: bool,
    /// Compile our own tools and the TUI binary instead of reusing or downloading
    /// prebuilts (an exact build does so anyway).
    pub no_prebuilt: bool,
    /// `build release --allow-dirty`: build the release from a tree with uncommitted changes;
    /// its manifest records `"dirty": true`.
    pub allow_dirty: bool,
    /// `build release --allow-test-hooks`: write the release ISO even though it carries
    /// test hooks, with a warning.
    pub allow_test_hooks: bool,
    /// `build release --allow-kconfig-drift`: build the release with a kernel built
    /// without options of the kconfig, with a warning.
    pub allow_kconfig_drift: bool,
    /// `--no-sources`: skip collecting the sources into the source store; the
    /// build's `sources.json` says skipped, and such an image cannot be published.
    pub no_sources: bool,
    /// Items waived on the owner's own word: `--without request:ID REASON`, `lock:NAME` or `pin:NAME`;
    /// the reason is printed in the release notes.
    pub without: Vec<(String, String)>,
    /// `--here`: build on this computer, not on the build machine.
    pub here: bool,
    /// `--plan`: say what would be done and do nothing.
    pub plan: bool,
}

const HERE_HELP: &str = "Build on this computer instead of the build machine";
const PLAN_HELP: &str = "Say what would be made current and where the image would be built; reads only";

/// `--without ID REASON`: the one way past an open request or a newer package, only on the
/// owner's word.
fn without_arg() -> Arg {
    Arg::new("without")
        .long("without")
        .num_args(2)
        .value_names(["ID", "REASON"])
        .action(clap::ArgAction::Append)
        .help("Waive one open request, newer package or newer program on the owner's own word: --without request:ID \"REASON\", lock:NAME or pin:NAME (printed in release notes)")
}

/// The `--no-sources` flag of every product build.
fn no_sources_arg() -> Arg {
    Arg::new("no_sources")
        .long("no-sources")
        .action(clap::ArgAction::SetTrue)
        .help("Skip collecting the sources into the source store (sources.json says skipped; such an image cannot be published)")
}

/// The `--allow-test-hooks` flag of every product build (only the release product checks).
fn allow_test_hooks_arg() -> Arg {
    Arg::new("allow_test_hooks")
        .long("allow-test-hooks")
        .action(clap::ArgAction::SetTrue)
        .help("Release build: write the release ISO even if it carries test hooks (a warning); publishing it then needs the same flag")
}

/// The `--allow-kconfig-drift` flag of every product build (only the release product checks).
fn allow_kconfig_drift_arg() -> Arg {
    Arg::new("allow_kconfig_drift")
        .long("allow-kconfig-drift")
        .action(clap::ArgAction::SetTrue)
        .help("Release build: go on with a kernel built without options of the kconfig (a warning); republish it with `cargo xtask kernel publish <distro>` instead")
}

/// The `--allow-dirty` flag of every product build (only the release product checks the tree).
fn allow_dirty_arg() -> Arg {
    Arg::new("allow_dirty")
        .long("allow-dirty")
        .action(clap::ArgAction::SetTrue)
        .help("Release build: go on from a tree with uncommitted changes; the manifest records \"dirty\": true")
}

/// The `--exact` flag of every product build.
fn exact_arg() -> Arg {
    Arg::new("exact")
        .long("exact")
        .action(clap::ArgAction::SetTrue)
        .help("Release build: reuse only what byte-identical Recipe and Ginux built")
}

/// The `--no-prebuilt` flag of every product build.
fn no_prebuilt_arg() -> Arg {
    Arg::new("no_prebuilt")
        .long("no-prebuilt")
        .action(clap::ArgAction::SetTrue)
        .help(
            "Compile our own tools and the TUI binary instead of reusing or downloading prebuilts",
        )
}

/// "The test-install-base ISO (input of the test-install-base and install scenarios)".
fn product_about(product: ProductId) -> String {
    let scenarios: Vec<&str> = product.scenarios().map(ScenarioId::key).collect();
    let list = match scenarios.split_last() {
        Some((last, [])) => format!("the {last} scenario"),
        Some((last, rest)) => format!("the {} and {last} scenarios", rest.join(", ")),
        None => return format!("The {product} ISO"),
    };
    format!("The {product} ISO (input of {list})")
}

impl FromArgMatches for ProductBuild {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let (name, sub) = matches
            .subcommand()
            .ok_or_else(|| clap::Error::new(ErrorKind::MissingSubcommand))?;
        let product = ProductId::from_name(name)
            .filter(|product| product.is_iso())
            .ok_or_else(|| clap::Error::new(ErrorKind::InvalidSubcommand))?;
        let mut without = Vec::new();
        if let Some(groups) = sub.get_occurrences::<String>("without") {
            for mut group in groups {
                let id = group.next().cloned().unwrap_or_default();
                let reason = group.next().cloned().unwrap_or_default();
                if id.trim().is_empty() || reason.trim().is_empty() {
                    return Err(clap::Error::raw(
                        ErrorKind::ValueValidation,
                        "--without needs an id and a non-empty reason: --without ID \"REASON\"",
                    ));
                }
                without.push((id, reason));
            }
        }
        Ok(Self {
            product,
            distros: DistroSelection::from_arg_matches(sub)?,
            exact: sub.get_flag("exact"),
            no_prebuilt: sub.get_flag("no_prebuilt"),
            allow_dirty: sub.get_flag("allow_dirty"),
            allow_test_hooks: sub.get_flag("allow_test_hooks"),
            allow_kconfig_drift: sub.get_flag("allow_kconfig_drift"),
            no_sources: sub.get_flag("no_sources"),
            without,
            here: sub.get_flag("here"),
            plan: sub.get_flag("plan"),
        })
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

impl Subcommand for ProductBuild {
    fn augment_subcommands(cmd: Command) -> Command {
        ProductId::iso_products().fold(cmd, |cmd, product| {
            cmd.subcommand(
                DistroSelection::augment_args(Command::new(product.name()))
                    .arg(exact_arg())
                    .arg(no_prebuilt_arg())
                    .arg(allow_dirty_arg())
                    .arg(allow_test_hooks_arg())
                    .arg(allow_kconfig_drift_arg())
                    .arg(no_sources_arg())
                    .arg(without_arg())
                    .arg(Arg::new("here").long("here").action(clap::ArgAction::SetTrue).help(HERE_HELP))
                    .arg(Arg::new("plan").long("plan").action(clap::ArgAction::SetTrue).help(PLAN_HELP))
                    .about(product_about(product))
                    .long_about(None),
            )
        })
    }

    fn augment_subcommands_for_update(cmd: Command) -> Command {
        Self::augment_subcommands(cmd)
    }

    fn has_subcommand(name: &str) -> bool {
        ProductId::from_name(name).is_some_and(ProductId::is_iso)
    }
}

/// A distro, or every distro with `--all`.
#[derive(Args)]
pub struct DistroSelection {
    #[arg(value_parser = DistroParser, required_unless_present = "all")]
    pub distro: Option<Distro>,
    /// Every distro.
    #[arg(long, conflicts_with = "distro")]
    pub all: bool,
}

impl DistroSelection {
    pub fn distros(&self) -> anyhow::Result<Vec<Distro>> {
        match (&self.distro, self.all) {
            (_, true) => Distro::all(),
            (Some(distro), false) => Ok(vec![distro.clone()]),
            (None, false) => Err(crate::util::exit::usage(
                "name a distro, or --all for every distro",
            )),
        }
    }
}

#[derive(Subcommand)]
pub enum PrebuiltCmd {
    /// Print the key of a prebuilt program: what CI computes to find or publish it.
    Key(PrebuiltArgs),
    /// Print every prebuilt part, one `<family> <name> [--distro <id>]` per line.
    List,
    /// Compile a prebuilt into the local cache (no download, no ISO) and print its key and
    /// cache directory; what CI publishes. Needs root, like every compile.
    Build(PrebuiltArgs),
    /// Take a tool package like an image build does (local cache, else a download of the
    /// release tools-<key16> or blood-<key16>, else a compile) and print its key, cache
    /// directory and where it came from. Elevates like `build`, since it may compile.
    Get(PrebuiltArgs),
    /// Upload the local cache entry of a prebuilt's current key to the prebuilt repository
    /// (LEVITATE_PREBUILT_REPO, default LevitateOS/prebuilt) with gh; never replaces an
    /// asset that differs. Build it first (an ISO build, or `build ... --no-prebuilt`).
    Publish(PrebuiltArgs),
    /// Compress the Recipe runtime image the installed Recipe ships and upload it to the
    /// release recipe-runtime-<digest16> of the prebuilt repository with gh; Recipe downloads
    /// it on first use.
    PublishRuntime,
}

#[derive(Args, Clone)]
pub struct PrebuiltArgs {
    /// `tools` (a tool package), `blood` (an unpromoted Blood port), `tui` (`install-tui`), `desktop-apps` (the Qt apps; the name is the distro), `display-server` (the X server compiled from source, XLibre on AcornOS; the name is the distro), `login-screen` (reclogin, compiled against the distro's own libpam, libinput and libxkbcommon; the name is the distro) or `core-utilities` (the Rust core utilities compiled for EmberOS; the name is the distro).
    #[arg(value_parser = ["tools", "blood", "tui", "desktop-apps", "display-server", "login-screen", "recsecret", "core-utilities"])]
    pub family: String,
    /// A tool package (recpart, recstrap, recab, levitate-recipe, install-split-pane), a Blood port (ab, agent, boot, firewall, guest, install-split, mcp, part, strap, update), a TUI binary, or for `desktop-apps`, `display-server`, `login-screen` and `core-utilities` the distro id.
    pub name: String,
    /// The distro whose libc the TUI binary is built for (needed for `tui`).
    #[arg(long, value_parser = DistroParser)]
    pub distro: Option<Distro>,
}

#[derive(Subcommand)]
pub enum KernelCmd {
    /// Fetch, configure, build, package and boot-test the pinned kernel; with --upload, publish it.
    ///
    /// Steps: fetch, config, build, package, boot, upload. It runs in the foreground, logs each
    /// step under .artifacts/kernel/<distro>/<release>/, prints a heartbeat every minute during
    /// the build, kills a build whose log stalls for 10 minutes (120 minute hard limit), and ends
    /// with a `[fail] <step>: <reason> (log: <path>)` line and a nonzero exit on failure. A rerun
    /// skips the steps that finished (state.json); --from redoes a step and the ones after it.
    /// Without --upload it stops after the boot test and prints what upload would do.
    Publish(PublishArgs),
}

#[derive(Args, Clone)]
pub struct PublishArgs {
    #[arg(value_parser = DistroParser)]
    pub distro: Distro,
    /// Also upload the assets to the GitHub release and repoint linux-prebuilt.rhai's digest.
    #[arg(long)]
    pub upload: bool,
    /// Redo this step and every step after it.
    #[arg(long, value_name = "STEP", value_parser = ["fetch", "config", "build", "package", "boot", "upload"])]
    pub from: Option<String>,
    /// make -j (default: half the CPUs).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(usize))]
    pub jobs: Option<usize>,
    /// A static busybox for the boot test (default: the one Recipe's busybox-static installs).
    #[arg(long, value_name = "PATH")]
    pub busybox: Option<PathBuf>,
}

#[derive(Args)]
pub struct KernelArgs {
    #[command(flatten)]
    pub distros: DistroSelection,
    /// Download the distro's prebuilt kernel instead of compiling.
    #[arg(long)]
    pub prebuilt: bool,
    /// Build (or download) again even if verified artifacts are present.
    #[arg(long)]
    pub rebuild: bool,
    /// Only say whether the installed kernel is the pinned one.
    #[arg(long, conflicts_with_all = ["prebuilt", "rebuild"])]
    pub check: bool,
}

#[derive(Args)]
pub struct RunArgs {
    #[command(flatten)]
    pub artifacts: ScenarioArtifacts,
    /// A scenario whose input it boots: its ISO, or the latest install's disk.
    #[arg(value_parser = Choices(runnable_scenarios))]
    pub scenario: ScenarioId,
    #[arg(value_parser = DistroParser)]
    pub distro: Distro,
    /// Wait for SSH on a forwarded port and open a shell over it (live scenarios).
    #[arg(long)]
    pub ssh: bool,
    /// Boot, check that it came up (and that SSH logs in, with --ssh), then stop. Needs no terminal.
    #[arg(long)]
    pub no_shell: bool,
    #[command(flatten)]
    pub boot: BootArgs,
    /// Host port forwarded to the guest's SSH (with --ssh). Default: a free one.
    #[arg(long, requires = "ssh")]
    pub ssh_port: Option<u16>,
    /// The layout of the install run test-installed-boot boots (live scenarios ignore it).
    #[arg(long, value_enum, default_value_t = recpart::InstallMode::Ab)]
    pub mode: recpart::InstallMode,
}

/// Boot injection and the SSH key the guest trusts.
#[derive(Args)]
pub struct BootArgs {
    /// Extra boot injection, KEY=VALUE[,KEY=VALUE...].
    #[arg(long, value_name = "KEY=VALUE[,...]")]
    pub inject: Option<String>,
    /// Extra boot injection from a KEY=VALUE file.
    #[arg(long, value_name = "PATH")]
    pub inject_file: Option<PathBuf>,
    /// Private key to log in with (its .pub is injected into live boots). Default:
    /// the repo key in .artifacts/ssh, created on first use.
    #[arg(long, value_name = "PATH")]
    pub ssh_key: Option<PathBuf>,
}

#[derive(Args)]
pub struct ScenarioArtifacts {
    /// Select the installed system profile and its existing installer artifacts.
    #[arg(long, default_value = "base", value_parser = str::parse::<distro_contract::profile::Flavour>)]
    pub flavour: distro_contract::profile::Flavour,
    /// Exact existing successful release run directory (no build or newest-product substitution).
    #[arg(long, value_name = "DIR")]
    pub release_run: Option<PathBuf>,
    /// Exact existing successful install run directory, booted through a disposable overlay.
    #[arg(long, value_name = "DIR")]
    pub install_run: Option<PathBuf>,
}

#[derive(Args)]
pub struct TestArgs {
    #[command(flatten)]
    pub artifacts: ScenarioArtifacts,
    /// A scenario, or all of them.
    #[arg(value_parser = Choices(test_selections))]
    pub scenario: TestSelection,
    #[arg(value_parser = DistroParser)]
    pub distro: Distro,
    /// Rerun even if the cached result for the same inputs passed.
    #[arg(long)]
    pub force: bool,
    /// Print a JSON summary of the results on stdout (progress goes to stderr).
    #[arg(long)]
    pub json: bool,
    /// The layout install installs, and the install run the installed-system
    /// scenarios boot (other-root needs ab).
    #[arg(long, value_enum, default_value_t = recpart::InstallMode::Ab)]
    pub mode: recpart::InstallMode,
    /// A published release, as <os>-<serial> (the GitHub release name, e.g. acornos-1).
    /// `update` installs it and updates from it (default: serial 1 and the channel's serial).
    /// `agent-mark` installs it A/B and probes it, instead of an install run.
    #[arg(long, value_name = "OS-SERIAL")]
    pub from_release: Option<String>,
    /// How `install` installs: `tools` runs the install tools over SSH; `ui` drives the
    /// install screen's apps through their real stories over `ssh -tt`, which also makes the
    /// user `scenario` (the `session` scenario needs a `ui` install run).
    #[arg(long, default_value = "tools", value_parser = parse_driver)]
    pub driver: distro_contract::runs::InstallDriver,
    #[command(flatten)]
    pub boot: BootArgs,
}

fn parse_driver(name: &str) -> Result<distro_contract::runs::InstallDriver, String> {
    use distro_contract::runs::InstallDriver;
    InstallDriver::from_name(name).ok_or_else(|| {
        let names: Vec<&str> = InstallDriver::ALL.iter().map(|d| d.as_str()).collect();
        format!("'{name}' is not a driver; use one of {}", names.join(", "))
    })
}

#[derive(Subcommand)]
pub enum CheckCmd {
    /// The terminal apps: typecheck, lint, format, render (also at the install screen's
    /// docs-pane size), snapshots and each app's stories.
    Tui {
        /// Rewrite snapshots from what the apps render now.
        #[arg(long)]
        bless: bool,
        /// Skip the per-package typecheck/lint/format scripts (the full
        /// `cargo xtask check` sweep just ran them).
        #[arg(long)]
        skip_scripts: bool,
    },
    /// The licence files of a built system, from a release run's system tree (no VM):
    /// AcornOS packages' licence folders and INDEX.txt, LevitateOS's %license files, and the
    /// project's third-party notices.
    Licences {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        /// The release run directory (default: the newest release build of the distro).
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
    },
    /// A signed release against the keys the oldest systems in use trust: the bases of
    /// serial 1 and of the serial the public channel names (published releases, downloaded
    /// once into .artifacts/releases-cache).
    TrustPath {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
        /// The release folder: release.json and release.json.sig.
        #[arg(long, value_name = "DIR")]
        dir: PathBuf,
        /// Accept that the systems on this published serial cannot verify the release (a key
        /// withdrawn on purpose); repeat for more.
        #[arg(long, value_name = "SERIAL")]
        break_trust_of: Vec<u64>,
    },
    /// A report for a system: our own open requests (docs/requested.toml), newer packages
    /// than the package locks have, then, for information only, other newer third-party
    /// versions (kernel, pinned programs, the MCP specification date). Fails when a request is
    /// open or a package is behind; the other versions stop nothing.
    Latest {
        #[arg(value_parser = DistroParser)]
        distro: Distro,
    },
}

/// A roomy terminal, as a developer runs the apps (columns, rows): `inspect`'s default
/// and the size `check tui` renders at, so a failing check reproduces without flags.
pub const INSPECT_SIZE: (u16, u16) = (120, 36);
/// How long to wait for an app to be idle (s).
pub const INSPECT_WAIT: u64 = 30;

#[derive(Args)]
pub struct InspectArgs {
    /// App name (its package.json `bin`).
    pub app: String,
    /// Open one of the app's stories (its manifest's `inspect.stories`), by name or number:
    /// its arguments, environment and keys come first.
    #[arg(long, value_name = "NAME|NUMBER")]
    pub story: Option<String>,
    /// The distro the app is told it runs on, for an app that takes one (without a story).
    #[arg(long, value_name = "ID", value_parser = DistroParser)]
    pub distro: Option<Distro>,
    /// Keys to type once it has drawn, one at a time (printf escapes: '\n', '\e[B', 'jj').
    #[arg(long, value_name = "KEYS")]
    pub input: Option<String>,
    /// Render every page the app lists (its manifest's `inspect.pages`).
    #[arg(long)]
    pub all_pages: bool,
    /// Terminal columns.
    #[arg(long, default_value_t = INSPECT_SIZE.0, value_parser = clap::value_parser!(u16).range(1..))]
    pub columns: u16,
    /// Terminal rows.
    #[arg(long, default_value_t = INSPECT_SIZE.1, value_parser = clap::value_parser!(u16).range(1..))]
    pub rows: u16,
    /// Give up if the app is not idle within this many seconds.
    #[arg(long, default_value_t = INSPECT_WAIT, value_parser = clap::value_parser!(u64).range(1..))]
    pub timeout_seconds: u64,
    /// Base directory (default `.artifacts/tui-inspect`); a new run folder is created
    /// under it, named by the app and the time.
    #[arg(long, value_name = "PATH")]
    pub out_dir: Option<PathBuf>,
    /// Also print the plain screen(s).
    #[arg(long)]
    pub stdout: bool,
    /// Also write ANSI screens (`.ansi`).
    #[arg(long)]
    pub ansi: bool,
    /// Keep raw terminal transcripts.
    #[arg(long)]
    pub keep_transcript: bool,
    /// Arguments passed to the app.
    #[arg(last = true)]
    pub args: Vec<String>,
}
