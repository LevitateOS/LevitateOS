use clap::Parser;

mod app;
mod cli;
mod tasks;
mod util;

/// `cargo xtask` is `cargo run`, which describes this package to the program it starts
/// (`CARGO_PKG_*`, `CARGO_MANIFEST_*`). Without this, every cargo that xtask starts gets those
/// variables too. ring's build script asks cargo to run it again when they change, so ring,
/// Recipe, distro-builder and xtask were compiled again inside every command that builds
/// something, and once more by the next `cargo xtask`.
fn forget_cargo_run() {
    let set_by_cargo = |name: &str| name.starts_with("CARGO_PKG_") || name.starts_with("CARGO_MANIFEST_");
    let names: Vec<_> = std::env::vars_os().map(|(name, _)| name).filter(|name| name.to_str().is_some_and(set_by_cargo)).collect();
    for name in names {
        // SAFETY: called first in `main`, before any other thread exists.
        unsafe { std::env::remove_var(name) };
    }
}

fn main() {
    forget_cargo_run();
    let cli = crate::cli::Cli::parse();
    if let Err(error) = crate::app::run(cli) {
        eprintln!("error: {error:#}");
        if let Some(fix) = crate::util::exit::producer_fix(&error) {
            eprintln!("  fix: {fix}");
        }
        std::process::exit(crate::util::exit::code_for(&error));
    }
}
