use anyhow::Result;

use crate::cli::{BaseCmd, CheckCmd, Cmd, KernelCmd, MirrorCmd, PrebuiltCmd, TuiCmd};
use crate::util::turn;

pub fn run(cli: crate::cli::Cli) -> Result<()> {
    // Heavy commands wait here for their turn, before they start any work or time limit.
    // `gate run` and `release recipe` parse their own arguments and take it themselves.
    let _turn = if is_heavy(&cli.cmd) {
        Some(turn::take(&turn::command_line())?)
    } else {
        None
    };
    match cli.cmd {
        Cmd::Release { args } => crate::tasks::releases::run(args),
        Cmd::Gate { args } => crate::tasks::gate::run(&args),
        Cmd::Pins { args } => crate::tasks::pins::run(&args),
        Cmd::Setup => crate::tasks::setup::setup(),
        Cmd::Doctor { json, packages: None } => crate::tasks::setup::doctor(json),
        Cmd::Doctor { packages: Some(family), .. } => crate::tasks::setup::packages(&family),
        Cmd::Build { what } => crate::tasks::build::run(what),
        Cmd::Kernel { what: KernelCmd::Publish(args) } => crate::tasks::kernels::publish(args),
        Cmd::Prebuilt { what } => crate::tasks::prebuilt::run(what),
        Cmd::Base { what: BaseCmd::Lock { distro, check } } => {
            crate::tasks::base::lock(&distro, check).map(|()| after_relock(check))
        }
        Cmd::Base { what: BaseCmd::Scripts { distro } } => crate::tasks::package_scripts::scripts(&distro),
        Cmd::Base { what: BaseCmd::Groups { distro, check } } => {
            crate::tasks::groups::groups(&distro, check).map(|()| after_relock(check))
        }
        Cmd::Base { what: BaseCmd::KernelDeps { check } } => {
            crate::tasks::base::kernel_deps_lock(check).map(|()| after_relock(check))
        }
        Cmd::Base { what: BaseCmd::BloodDeps { check } } => {
            crate::tasks::base::blood_deps_lock(check).map(|()| after_relock(check))
        }
        Cmd::Mirror { what: MirrorCmd::Check { repo, upstream, mirror } } => {
            crate::tasks::mirror::check(crate::tasks::mirror::CheckArgs { repo, upstream, mirror })
        }
        Cmd::Mirror { what: MirrorCmd::Sync } => crate::tasks::mirror::sync(),
        Cmd::Mirror { what: MirrorCmd::Fetch { repo, mirror } } => {
            crate::tasks::mirror::fetch(crate::tasks::mirror::FetchArgs { repo, mirror })
        }
        Cmd::Run(args) => crate::tasks::scenarios::run(args),
        Cmd::Test(args) => crate::tasks::scenarios::test(args),
        Cmd::Status { distro, json } => crate::tasks::scenarios::status(&distro, json),
        Cmd::Progress { distro, once } => crate::tasks::progress::run(distro.as_ref(), once),
        Cmd::Reset { distro } => crate::tasks::scenarios::reset(&distro),
        Cmd::Gen { check } => crate::tasks::generate::run(check),
        Cmd::Check { what: None, again, distros } => {
            let ids: Vec<String> = distros.iter().map(|distro| distro.id().to_string()).collect();
            crate::tasks::check::run(again, &ids)
        }
        Cmd::Check {
            what: Some(CheckCmd::Latest { distro }),
            ..
        } => crate::tasks::latest::run(&distro),
        Cmd::Check { what: Some(CheckCmd::Tui { bless, skip_scripts }), .. } => {
            crate::tasks::tui::check::run(bless, skip_scripts)
        }
        Cmd::Check {
            what: Some(CheckCmd::Licences { distro, dir }),
            ..
        } => crate::tasks::licence_check::run(distro.id(), dir),
        Cmd::Check {
            what: Some(CheckCmd::TrustPath { distro, dir, break_trust_of }),
            ..
        } => {
            let root = crate::util::repo::repo_root()?;
            let variant = distro_contract::load(&root, distro.id())?;
            let report =
                crate::tasks::trust_path::check(&root, &variant.contract.identity.os_id, &dir, &break_trust_of, false)?;
            println!("{report}");
            Ok(())
        }
        Cmd::Tui { cmd: TuiCmd::List { app: None } } => crate::tasks::tui::list(),
        Cmd::Tui { cmd: TuiCmd::List { app: Some(app) } } => crate::tasks::tui::stories(&app),
        Cmd::Tui { cmd: TuiCmd::Run(mut line) } => {
            let app = line.remove(0);
            crate::tasks::tui::run(app, line)
        }
        Cmd::Inspect(args) => crate::tasks::tui::inspect::run(args),
        Cmd::Queue { limit: Some(_), command } if command.is_empty() => {
            Err(crate::util::exit::usage("--limit needs a command: cargo xtask queue --limit MINUTES -- COMMAND ARG..."))
        }
        Cmd::Queue { limit, command } => levitate_queue::queue::run(limit, &command),
    }
}

/// Compiles a product or boots a VM without anybody at it. Not `run`: a VM somebody uses
/// by hand may stay open for hours.
fn is_heavy(cmd: &Cmd) -> bool {
    match cmd {
        Cmd::Build { what } => crate::tasks::build::runs_here(what),
        Cmd::Kernel { what: KernelCmd::Publish(_) } | Cmd::Test(_) => true,
        Cmd::Prebuilt { what } => !matches!(what, PrebuiltCmd::Key(_) | PrebuiltCmd::List),
        _ => false,
    }
}

/// A relock that wrote new pins ends by saying how many of the pinned files
/// the mirror lacks (it never fails on that).
fn after_relock(check: bool) {
    if !check {
        crate::tasks::mirror::after_relock();
    }
}
