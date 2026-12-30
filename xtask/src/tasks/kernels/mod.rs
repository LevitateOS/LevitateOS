//! `build kernel`: the CLI arm. distro-builder's
//! kernel module owns the kernel (its pin, the Recipe run, the bundle check).

use anyhow::{Context, Result};
use distro_builder::kernel::{self, KernelStatus, Source};

mod publish;
pub use publish::publish;

use crate::cli::{Distro, KernelArgs};
use crate::util::distro_builder::elevated;

/// The command that installs `distro`'s kernel, by the name of the system it takes it from.
pub fn fix(distro: &Distro) -> String {
    let variant = crate::util::repo::repo_root().ok().and_then(|root| distro_contract::load(&root, distro.id()).ok());
    let from = variant.map_or_else(|| distro.id().to_string(), |v| v.kernel_variant_id().to_string());
    format!("cargo xtask build kernel {from} --prebuilt (download) or cargo xtask build kernel {from}")
}

/// `distro`'s installed kernel release, or why it is not usable
/// ("not built: ..." or "mismatch: ..."). Root asks: only root reads the folder of Recipe's outputs.
pub fn status(distro: &Distro) -> Result<Result<String, String>> {
    let root = crate::util::repo::repo_root()?;
    if elevated() {
        let said = as_root(&root, &["build", "kernel", distro.id(), "--check"])?;
        let said = said.trim();
        return Ok(said.strip_prefix(READY).map(str::to_string).ok_or_else(|| said.to_string()));
    }
    let variant = distro_contract::load(&root, distro.id())?;
    Ok(match kernel::status(&variant)? {
        KernelStatus::Ready(release) => Ok(release),
        KernelStatus::Missing(reason) => Err(format!("not built: {reason}")),
        KernelStatus::Mismatch(reason) => Err(format!("mismatch: {reason}")),
    })
}

/// What `--check` says before the release of a usable kernel.
const READY: &str = "ready: ";

fn as_root(root: &std::path::Path, args: &[&str]) -> Result<String> {
    let args: Vec<&std::ffi::OsStr> = args.iter().map(AsRef::as_ref).collect();
    crate::util::distro_builder::run_self(root, &args)
}

pub fn build(args: KernelArgs) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let source = if args.prebuilt {
        Source::Prebuilt
    } else {
        Source::Compile
    };
    for distro in args.distros.distros()? {
        if args.check {
            match status(&distro)? {
                Ok(release) => println!("{READY}{release}"),
                Err(reason) => println!("{reason}"),
            }
            continue;
        }
        // Recipe's helper for Ginux is root's, so the install runs as root like an image build.
        if elevated() {
            let mut again = vec!["build", "kernel", distro.id()];
            again.extend(args.prebuilt.then_some("--prebuilt"));
            again.extend(args.rebuild.then_some("--rebuild"));
            as_root(&root, &again)?;
            continue;
        }
        let variant = distro_contract::load(&root, distro.id())?;
        if let Some(from) = &variant.contract.kernel_from {
            eprintln!(
                "[skip] {} uses {}'s kernel unchanged (kernel_from = \"{from}\")",
                distro.id(),
                from
            );
            continue;
        }
        eprintln!(
            "[info] {} kernel: {}",
            distro.id(),
            kernel::pin(&variant)?.release
        );
        if !args.rebuild
            && let KernelStatus::Ready(release) = kernel::status(&variant)?
        {
            eprintln!(
                "[skip] {} kernel {release} is installed (--rebuild to install it again)",
                distro.id()
            );
            continue;
        }
        let release = kernel::install(&variant, &source, args.rebuild)
            .with_context(|| format!("installing the {} kernel", distro.id()))?;
        eprintln!("[ok] {}: {release}", distro.id());
    }
    Ok(())
}
