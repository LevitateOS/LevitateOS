//! `build`: products and kernels through distro-builder.

use anyhow::Result;
use std::path::PathBuf;

use crate::cli::{BuildCmd, Distro, ProductBuild};
use crate::tasks::renew::Image;
use distro_builder::cli::Command;
use distro_contract::profile::Flavour;
use distro_contract::ProductId;

pub fn run(what: BuildCmd) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    // A release build refuses an os_version that is not three plain numbers, already published for
    // the system, or not higher than its last published version, before anything is built.
    if let BuildCmd::Product(build) = &what
        && build.product == ProductId::Release
    {
        for distro in build.distros.distros()? {
            let variant = distro_contract::load(&root, distro.id())?;
            let identity = &variant.contract.identity;
            crate::tasks::release::check_version(
                &identity.os_id,
                &identity.os_name,
                identity.release_serial,
                &identity.os_version,
            )
            .map_err(|error| anyhow::anyhow!("{} release version check: {error:#}", distro.id()))?;
        }
    }
    // No image build starts while something in it is not the newest. On the development computer
    // that is put right first, and the image is built on the build machine.
    let container_without;
    let image = match &what {
        BuildCmd::Product(build) => Some(Image {
            distros: build.distros.distros()?,
            without: &build.without,
            kernel: true,
            here: build.here,
            plan: build.plan,
        }),
        BuildCmd::Erofs { distro, here, plan, .. } => {
            Some(Image { distros: vec![distro.clone()], without: &[], kernel: false, here: *here, plan: *plan })
        }
        BuildCmd::Container { distro, without, here, plan } => {
            has_container(distro)?;
            container_without = waivers(without)?;
            Some(Image { distros: vec![distro.clone()], without: &container_without, kernel: false, here: *here, plan: *plan })
        }
        _ => None,
    };
    let is_image = image.is_some();
    if let Some(image) = image
        && !crate::tasks::renew::prepare(&root, &image)?
    {
        return Ok(());
    }
    match what {
        BuildCmd::Product(build) => product_isos(build)?,
        BuildCmd::Kernel(args) => crate::tasks::kernels::build(args)?,
        BuildCmd::RootfsSource { distro, desktop, refresh } => crate::util::distro_builder::run(
            &root,
            &Command::PreseedRootfsSource {
                distro: distro.id().to_string(),
                flavour: if desktop { Flavour::Desktop } else { Flavour::Base },
                refresh,
            },
        )?,
        BuildCmd::Erofs { product, distro, .. } => erofs(product, &distro)?,
        BuildCmd::Container { distro, .. } => container(&distro)?,
    }
    if is_image { crate::tasks::fresh::image_built(&root) } else { Ok(()) }
}

/// Whether this computer does the work, and so takes its turn for heavy jobs.
pub fn runs_here(what: &BuildCmd) -> bool {
    match what {
        BuildCmd::Product(build) => crate::tasks::renew::builds_here(build.here, build.plan),
        BuildCmd::Erofs { here, plan, .. } | BuildCmd::Container { here, plan, .. } => crate::tasks::renew::builds_here(*here, *plan),
        BuildCmd::Kernel(args) => !args.check,
        BuildCmd::RootfsSource { .. } => true,
    }
}

/// The `--without ID REASON` pairs of the container build.
fn waivers(without: &[String]) -> Result<Vec<(String, String)>> {
    without
        .chunks(2)
        .map(|pair| match pair {
            [id, reason] if !id.trim().is_empty() && !reason.trim().is_empty() => Ok((id.clone(), reason.clone())),
            _ => Err(crate::util::exit::usage("--without needs an id and a non-empty reason: --without ID \"REASON\"")),
        })
        .collect()
}

/// The ISO of the latest successful build of a product, if any.
pub fn latest_iso(distro: &Distro, product: ProductId) -> Result<Option<PathBuf>> {
    let root = crate::util::repo::repo_root()?;
    Ok(distro_contract::runs::latest_release_iso(&root, distro.id(), product)?)
}

fn product_isos(build: ProductBuild) -> Result<()> {
    let ProductBuild {
        product,
        distros,
        exact,
        no_prebuilt,
        allow_dirty,
        allow_test_hooks,
        allow_kconfig_drift,
        no_sources,
        without: _,
        here: _,
        plan: _,
    } = build;
    let distros = &distros.distros()?;
    let root = crate::util::repo::repo_root()?;
    for distro in distros {
        if let Err(reason) = crate::tasks::kernels::status(distro)? {
            return Err(crate::util::exit::missing(
                format!("the {} kernel is {reason}", distro.id()),
                crate::tasks::kernels::fix(distro),
            ));
        }
    }
    // `build release` also builds test-release from the same parts: the
    // scenarios boot that one, since release media carry no test hooks.
    let products: &[ProductId] = if product == ProductId::Release {
        &[ProductId::Release, ProductId::TestRelease]
    } else {
        std::slice::from_ref(&product)
    };
    for distro in distros {
        // The builder runs as root: a system's first build must not make the folder root's, because the
        // scenarios write beside the releases as the user.
        std::fs::create_dir_all(distro_contract::runs::distro_output_dir(&root, distro.id()).join("releases"))?;
        for &product in products {
            crate::util::distro_builder::run(
                &root,
                &Command::ReleaseBuild {
                    product,
                    distro: distro.id().to_string(),
                    exact,
                    no_prebuilt,
                    allow_dirty,
                    allow_test_hooks,
                    allow_kconfig_drift,
                    no_sources,
                },
            )?;
            if let Some(iso) = latest_iso(distro, product)? {
                println!("built: {}", iso.display());
            }
            if let Some(scenario) = product.next_scenario() {
                println!("next:  cargo xtask test {scenario} {}", distro.id());
            }
        }
    }
    Ok(())
}

fn erofs(product: ProductId, distro: &Distro) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let prepared = distro_contract::runs::prepared_dir(&root, distro.id(), product);
    if prepared.exists() {
        std::fs::remove_dir_all(&prepared)?;
    }
    std::fs::create_dir_all(&prepared)?;
    crate::util::distro_builder::run(
        &root,
        &Command::ProductPrepare { product, distro: distro.id().to_string(), output: prepared.clone() },
    )?;
    crate::util::distro_builder::run(&root, &Command::ProductErofs { prepared: prepared.clone() })?;
    println!("built: {}", prepared.display());
    Ok(())
}

/// The container is made of AcornOS only.
fn has_container(distro: &Distro) -> Result<()> {
    if distro.id() != "acorn" {
        return Err(crate::util::exit::usage(format!(
            "the container image, AcornOCI, is built from acorn; '{}' has none",
            distro.id()
        )));
    }
    Ok(())
}

/// Prepare the `container` product, AcornOCI, from the AcornOS base and pack its OCI image
/// (no ISO, no EROFS).
fn container(distro: &Distro) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let product = ProductId::Container;
    crate::util::distro_builder::run(
        &root,
        &Command::ReleaseBuild {
            product,
            distro: distro.id().to_string(),
            exact: false,
            no_prebuilt: false,
            allow_dirty: false,
            allow_test_hooks: false,
            allow_kconfig_drift: false,
            no_sources: false,
        },
    )?;
    let (dir, _) = distro_contract::runs::latest_success(&distro_contract::runs::release_dir(
        &root,
        distro.id(),
        product,
    ))?
    .ok_or_else(|| anyhow::anyhow!("the container build left no successful run"))?;
    println!("built: {}", dir.join("acornoci.oci.tar").display());
    Ok(())
}
