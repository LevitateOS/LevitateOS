use anyhow::Result;
use clap::{Parser, Subcommand};
use serde::Serialize;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use recboot::esp::{self, Level};
use recboot::loader::{self, Layout};
use recboot::vars::Efi;

/// How often `refresh --after-boot` looks again, and for how long at most
/// (recab's own startup timeout).
const POLL: Duration = Duration::from_secs(10);
const WAIT: Duration = Duration::from_secs(1800);

#[derive(Parser)]
#[command(name = "recboot", version)]
#[command(about = "The boot loader on the EFI system partition, its fallback copy and the firmware boot entry")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show the loader on the ESP, the root's loader, the fallback and the firmware entries.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Put the root's systemd-boot on the ESP when it is newer (the first run
    /// moves the loader into EFI/<ID>/), and write the firmware entries.
    Refresh {
        /// Wait (up to 30 minutes) until this boot's entry is the boot
        /// default, and change nothing if it never is: the proven-boot gate.
        #[arg(long)]
        after_boot: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Serialize)]
struct Status {
    schema_version: u32,
    esp: String,
    esp_warnings: Vec<String>,
    loader: String,
    loader_version: Option<String>,
    previous_version: Option<String>,
    root_version: Option<String>,
    fallback: String,
    firmware_writable: Option<String>,
    firmware_entries: Vec<FirmwareEntry>,
    secure_boot: Option<bool>,
}

#[derive(Serialize)]
struct FirmwareEntry {
    number: String,
    description: String,
    file: String,
    file_exists: bool,
}

#[derive(Serialize)]
struct Refresh {
    schema_version: u32,
    /// `current`, `updated`, `migrated`, `waited` (the boot was never
    /// proven; nothing changed) or `failed: <text>`.
    loader: String,
    /// `ok`, `cannot-write: <text>`, or null when not reached.
    firmware_entry: Option<String>,
    notes: Vec<String>,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("recboot: {err:#}");
            ExitCode::from(if recboot::is_refused(&err) { 21 } else { 1 })
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let root = Path::new("/");
    let mount = Path::new(recpart::policy::ESP_MOUNT);
    match cli.cmd {
        Cmd::Status { json } => {
            let efi = Efi::system();
            let checked = esp::check(mount, Level::Running, false)?;
            let layout = Layout::new(mount, root)?;
            let entries = recboot::firmware::ours(&efi, &checked.partition, |f| layout.is_ours_entry_file(f))?
                .into_iter()
                .map(|(n, description, file)| {
                    let rel = recboot::firmware::esp_relative(&file);
                    FirmwareEntry {
                        number: format!("Boot{n:04X}"),
                        description,
                        file_exists: recboot::firmware::exists_on(mount, &rel),
                        file,
                    }
                })
                .collect();
            let status = Status {
                schema_version: 1,
                esp: checked.partition.device.display().to_string(),
                esp_warnings: checked.warnings,
                loader: layout.loader_rel(),
                loader_version: layout.version(&layout.loader_rel())?,
                previous_version: layout.version(&layout.previous_rel())?,
                root_version: std::fs::read(layout.source(root)).ok().as_deref().and_then(recboot::pe::loader_version),
                fallback: layout.owner(&layout.fallback_rel())?.word().to_string(),
                firmware_writable: efi.can_write().err(),
                firmware_entries: entries,
                secure_boot: efi.secure_boot(),
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                print_status(&status, &layout);
            }
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Refresh { after_boot, json } => {
            let efi = Efi::system();
            let report = |r: &Refresh| {
                if json {
                    println!("{}", serde_json::to_string(r).expect("plain data"));
                } else {
                    for note in &r.notes {
                        println!("recboot: {note}");
                    }
                    println!("recboot: loader {}{}", r.loader, r.firmware_entry.as_ref().map(|f| format!("; firmware entry {f}")).unwrap_or_default());
                }
            };
            let os = recboot::os::Os::of(root)?;
            if after_boot {
                let started = Instant::now();
                loop {
                    match loader::proven_boot(&efi, mount, &os.id)? {
                        Ok(_) => break,
                        Err(why) if started.elapsed() >= WAIT || why.contains("LoaderEntrySelected") => {
                            report(&Refresh {
                                schema_version: 1,
                                loader: "waited".into(),
                                firmware_entry: None,
                                notes: vec![format!("this boot is not proven ({why}), so the boot loader was not changed")],
                            });
                            return Ok(ExitCode::SUCCESS);
                        }
                        Err(_) => std::thread::sleep(POLL),
                    }
                }
            }
            let result = (|| -> Result<Refresh> {
                let checked = esp::check(mount, Level::Running, false)?;
                let layout = Layout::new(mount, root)?;
                let refreshed = layout.refresh(root, &efi, &checked.partition)?;
                let mut notes = checked.warnings;
                notes.extend(refreshed.notes);
                if let Some(note) = loader::private_esp_fstab(root)? {
                    notes.push(note);
                }
                Ok(Refresh {
                    schema_version: 1,
                    loader: refreshed.loader.word().into(),
                    firmware_entry: Some(refreshed.firmware.words()),
                    notes,
                })
            })();
            match result {
                Ok(r) => {
                    report(&r);
                    Ok(ExitCode::SUCCESS)
                }
                Err(err) => {
                    report(&Refresh {
                        schema_version: 1,
                        loader: format!("failed: {err:#}"),
                        firmware_entry: None,
                        notes: Vec::new(),
                    });
                    Err(err)
                }
            }
        }
    }
}

fn print_status(s: &Status, layout: &Layout) {
    println!("ESP: {}", s.esp);
    for w in &s.esp_warnings {
        println!("  warning: {w}");
    }
    println!(
        "Loader: {} ({})",
        s.loader,
        s.loader_version.as_deref().unwrap_or("missing")
    );
    if let Some(v) = &s.previous_version {
        println!("Previous loader: {} ({v})", layout.previous_rel());
    }
    println!("This root's loader: {}", s.root_version.as_deref().unwrap_or("missing"));
    let fallback = match s.fallback.as_str() {
        "ours" => "holds this OS's loader",
        "absent" => "missing",
        _ => "belongs to another system (left as it is)",
    };
    println!("Fallback {}: {fallback}", layout.fallback_rel());
    match &s.firmware_writable {
        None => println!("Firmware variables: writable"),
        Some(why) => println!("Firmware variables: cannot be written ({why})"),
    }
    if s.firmware_entries.is_empty() {
        println!("Firmware entries: none of this OS");
    }
    for e in &s.firmware_entries {
        println!(
            "Firmware entry {}: {} -> {}{}",
            e.number,
            e.description,
            e.file,
            if e.file_exists { "" } else { " (the file is missing)" }
        );
    }
    match s.secure_boot {
        Some(true) => println!("Secure Boot: on"),
        Some(false) => println!("Secure Boot: off"),
        None => println!("Secure Boot: unknown"),
    }
}
