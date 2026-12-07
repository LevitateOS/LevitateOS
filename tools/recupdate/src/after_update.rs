//! `recupdate after-update`: the base-move check, once per release, at boot.
//!
//! An update replaces the whole base. A program the person installed on top of it (any package
//! of Recipe's system receipt other than the base) may need a library the new base no longer
//! has: most of all after a base move, such as AcornOS from Alpine v3.24 to v3.25. The update
//! itself cannot check it: `apply-release` runs in the booted root's Recipe, before the new
//! base runs. So the new base checks itself on its first boot.
//!
//! The job runs at every boot (a systemd unit enabled by a link under `/usr/lib`, an OpenRC
//! script in the `default` runlevel) and does nothing unless the serial of the installed release
//! (`/usr/lib/levitate/release.json`) differs from [`CHECKED_SERIAL`]. It then runs
//! `recipe --system check-libraries --json`, which reads files and runs nothing, and writes
//! [`AFTER_UPDATE`]: one entry per package whose programs need a library the root no longer has,
//! with the way forward Recipe gives. The serial is recorded only when the check ran, so a check
//! that could not run is tried again at the next boot. The job never fails the boot: every
//! problem is written into the file and printed, and it exits 0.
//!
//! `recupdate notify-user` shows one notice per entry (`notify::after_update`).

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::process::Command;

/// The serial whose check ran, in the state folder.
pub const CHECKED_SERIAL: &str = "checked-serial";
/// The result of the last check, in the state folder.
pub const AFTER_UPDATE: &str = "after-update.json";

/// One package whose programs need libraries the root no longer has.
#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    pub package: String,
    /// The missing libraries (`DT_NEEDED` names), sorted.
    pub libraries: Vec<String>,
    /// The package's files that need them, relative to the root.
    pub files: Vec<String>,
    /// The command that repairs it, as Recipe gives it.
    pub way_forward: String,
}

impl Entry {
    /// The line a person reads.
    pub fn message(&self) -> String {
        let libraries = match self.libraries.as_slice() {
            [] => "a library".to_owned(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        };
        format!(
            "After this release, '{}' needs {libraries}, which the system no longer has. Way forward: {}",
            self.package, self.way_forward
        )
    }
}

/// [`AFTER_UPDATE`].
#[derive(Serialize, Deserialize)]
pub struct Report {
    pub schema: u32,
    /// The release this check is for.
    pub serial: u64,
    pub version: String,
    pub checked_at: String,
    pub entries: Vec<Entry>,
    /// Why the check could not run (then `entries` is empty and it runs again at the next boot).
    pub error: Option<String>,
}

/// The output of `recipe --system check-libraries --json`.
#[derive(Deserialize)]
struct CheckLibraries {
    schema_version: u32,
    broken: Vec<Broken>,
}

#[derive(Deserialize)]
struct Broken {
    package: String,
    file: String,
    missing: Vec<String>,
    way_forward: String,
}

pub fn run() -> Result<()> {
    if let Err(error) = check() {
        eprintln!("recupdate after-update: {error:#}");
    }
    Ok(())
}

fn check() -> Result<()> {
    let installed = crate::release::installed()?;
    let dir = crate::check::state_dir();
    let checked = dir.join(CHECKED_SERIAL);
    if fs::read_to_string(&checked)
        .ok()
        .and_then(|text| text.trim().parse::<u64>().ok())
        == Some(installed.serial)
    {
        return Ok(());
    }
    let (entries, error) = match check_libraries() {
        Ok(entries) => (entries, None),
        Err(error) => (Vec::new(), Some(format!("the library check could not run: {error:#}"))),
    };
    let report = Report {
        schema: 1,
        serial: installed.serial,
        version: installed.version,
        checked_at: crate::util::now_rfc3339(),
        entries,
        error,
    };
    fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    let mut text = serde_json::to_vec_pretty(&report)?;
    text.push(b'\n');
    crate::util::write_atomic(&dir.join(AFTER_UPDATE), &text, 0o644)?;
    if let Some(error) = &report.error {
        bail!("{error}; it runs again at the next boot");
    }
    crate::util::write_atomic(&checked, format!("{}\n", report.serial).as_bytes(), 0o644)?;
    for entry in &report.entries {
        println!("{}", entry.message());
    }
    Ok(())
}

/// Runs Recipe's library check on the booted root and groups its findings by package.
fn check_libraries() -> Result<Vec<Entry>> {
    let recipe = crate::util::which("recipe").context("'recipe' is not on PATH")?;
    let output = Command::new(&recipe)
        .args(["--system", "check-libraries", "--json"])
        .output()
        .with_context(|| format!("running {}", recipe.display()))?;
    ensure!(
        output.status.success(),
        "{} --system check-libraries --json failed ({}): {}",
        recipe.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let parsed: CheckLibraries = serde_json::from_slice(&output.stdout)
        .context("recipe --system check-libraries --json printed no report this recupdate reads")?;
    ensure!(
        parsed.schema_version == 1,
        "recipe --system check-libraries printed schema {}, this recupdate reads schema 1",
        parsed.schema_version
    );
    let mut entries: Vec<Entry> = Vec::new();
    for broken in parsed.broken {
        let entry = match entries.iter_mut().find(|e| e.package == broken.package) {
            Some(entry) => entry,
            None => {
                entries.push(Entry {
                    package: broken.package.clone(),
                    libraries: Vec::new(),
                    files: Vec::new(),
                    way_forward: broken.way_forward.clone(),
                });
                entries.last_mut().expect("just pushed")
            }
        };
        entry.files.push(broken.file);
        entry.libraries.extend(broken.missing);
        entry.libraries.sort();
        entry.libraries.dedup();
    }
    Ok(entries)
}

/// The last report, when a check has written one.
pub fn read_report() -> Option<Report> {
    let path = crate::check::state_dir().join(AFTER_UPDATE);
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}
