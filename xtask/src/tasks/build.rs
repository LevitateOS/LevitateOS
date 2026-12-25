//! `build`: products and kernels through distro-builder.

use anyhow::Result;
use std::path::PathBuf;

use crate::cli::{BuildCmd, Distro, ProductBuild};
use distro_builder::cli::Command;
use distro_contract::profile::Flavour;
use distro_contract::ProductId;

pub fn run(what: BuildCmd) -> Result<()> {
    // No image build starts, and nothing is written or elevated, while something of ours or a
    // locked package is not current.
    let root = crate::util::repo::repo_root()?;
    match &what {
        BuildCmd::Product(build) => {
            let distros: Vec<String> = build.distros.distros()?.iter().map(|d| d.id().to_string()).collect();
            crate::tasks::fresh::require_current(&root, &distros, &build.without)?;
        }
        BuildCmd::Erofs { distro, .. } => {
            crate::tasks::fresh::require_current(&root, &[distro.id().to_string()], &[])?;
        }
        BuildCmd::Container { distro, without } => {
            let pairs: Vec<(String, String)> = without
                .chunks(2)
                .map(|pair| match pair {
                    [id, reason] => Ok((id.clone(), reason.clone())),
                    _ => Err(crate::util::exit::usage(
                        "--without needs an id and a reason: --without ID \"REASON\"",
                    )),
                })
                .collect::<Result<Vec<_>>>()?;
            for (id, reason) in &pairs {
                if id.trim().is_empty() || reason.trim().is_empty() {
                    return Err(crate::util::exit::usage(
                        "--without needs an id and a non-empty reason: --without ID \"REASON\"",
                    ));
                }
            }
            crate::tasks::fresh::require_current(&root, &[distro.id().to_string()], &pairs)?;
        }
        _ => {}
    }
    match what {
        BuildCmd::Product(build) => product_isos(build),
        BuildCmd::Kernel(args) => crate::tasks::kernels::build(args),
        BuildCmd::RootfsSource { distro, desktop, refresh } => crate::util::distro_builder::run(
            &crate::util::repo::repo_root()?,
            &Command::PreseedRootfsSource {
                distro: distro.id().to_string(),
                flavour: if desktop { Flavour::Desktop } else { Flavour::Base },
                refresh,
            },
        ),
        BuildCmd::Erofs { product, distro } => erofs(product, &distro),
        BuildCmd::Container { distro, without: _ } => container(&distro),
    }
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

/// Prepare the `container` product, AcornOCI, from the AcornOS base and pack its OCI image
/// (no ISO, no EROFS). Refused for any distro but `acorn` before anything builds.
fn container(distro: &Distro) -> Result<()> {
    if distro.id() != "acorn" {
        return Err(crate::util::exit::usage(format!(
            "the container image, AcornOCI, is built from acorn; '{}' has none",
            distro.id()
        )));
    }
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
