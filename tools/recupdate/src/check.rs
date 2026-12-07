//! `recupdate check` and `recupdate notice`.

use anyhow::Result;
use serde_json::{json, Value};
use std::path::PathBuf;

pub const DEFAULT_STATE_DIR: &str = "/var/lib/recupdate";

pub fn state_dir() -> PathBuf {
    crate::util::env_path("RECUPDATE_STATE_DIR", DEFAULT_STATE_DIR)
}

/// The answer of one check, in the JSON shape of section 10.
pub fn report() -> Result<Value> {
    let os = crate::release::os_release()?;
    let installed = crate::release::installed()?;
    let channel = crate::release::load_channel(crate::trust::Need::BestEffort)?;
    Ok(build_report(&os, &installed, &channel))
}

/// The report of section 10 from the three things a check reads.
fn build_report(
    os: &crate::release::OsRelease,
    installed: &crate::release::Installed,
    channel: &crate::release::Verified,
) -> Value {
    let m = &channel.manifest;
    let available = if m.serial > installed.serial {
        json!({
            "version": m.version,
            "serial": m.serial,
            "date": m.date,
            "notes": m.notes,
            "download_bytes": m.download_bytes(),
        })
    } else {
        Value::Null
    };
    // An apply that began changing the system and did not finish (`recupdate apply` finishes
    // it). An unreadable record counts as one: apply reports what is wrong with it.
    let interrupted = match crate::apply::read_intent() {
        Ok(Some(intent)) => json!({ "version": intent.version, "serial": intent.serial }),
        Ok(None) => Value::Null,
        Err(_) => json!({ "version": "", "serial": 0 }),
    };
    json!({
        "schema": 1,
        "os": os.id,
        "installed": { "version": installed.version, "serial": installed.serial },
        "available": available,
        "interrupted": interrupted,
        "checked_at": crate::util::now_rfc3339(),
        "channel": channel.freshness.as_ref().map(|f| f.to_json()),
        "revocations": channel.revocations,
        "revocation_list": { "date": channel.list_date, "notes": channel.revocation_notes },
    })
}

/// The report of a channel that downloaded and was refused: no `available`, and the one-line
/// reason in `channel.error`.
fn rejected_report(
    os: &crate::release::OsRelease,
    installed: &crate::release::Installed,
    error: &anyhow::Error,
) -> Value {
    let line = format!("{error:#}").replace('\n', " ");
    json!({
        "schema": 1,
        "os": os.id,
        "installed": { "version": installed.version, "serial": installed.serial },
        "available": null,
        "interrupted": null,
        "checked_at": crate::util::now_rfc3339(),
        "channel": { "error": line },
        "revocations": "unchecked",
    })
}

/// The stale warning's text in a report, if any.
pub fn stale_message(report: &Value) -> Option<&str> {
    report["channel"]["stale"]["message"].as_str()
}

pub fn check(json: bool) -> Result<()> {
    let report = report()?;
    if json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        if let Some(message) = stale_message(&report) {
            println!("{message}");
        }
        if report["revocations"] == "unchecked" {
            println!(
                "The list of withdrawn release keys could not be checked online; the list this computer knows ({}) was used.",
                report["revocation_list"]["date"].as_str().unwrap_or("")
            );
        }
        for note in report["revocation_list"]["notes"].as_array().into_iter().flatten() {
            eprintln!("recupdate: {}", note.as_str().unwrap_or(""));
        }
        let installed = &report["installed"];
        if let Some(i) = report["interrupted"].as_object() {
            println!(
                "an update to {} (serial {}) was interrupted; run `recupdate apply` as root to finish it",
                i["version"].as_str().unwrap_or(""),
                i["serial"].as_u64().unwrap_or(0)
            );
        }
        match report["available"].as_object() {
            Some(a) => println!(
                "{} {} is available (installed: {}); download {} MiB",
                report["os"].as_str().unwrap_or(""),
                a["version"].as_str().unwrap_or(""),
                installed["version"].as_str().unwrap_or(""),
                a["download_bytes"].as_u64().unwrap_or(0) / (1024 * 1024)
            ),
            None => println!(
                "{} {} is up to date",
                report["os"].as_str().unwrap_or(""),
                installed["version"].as_str().unwrap_or("")
            ),
        }
    }
    Ok(())
}

/// Run the check and write `available.json`; the background job of the daily timer.
///
/// A check that could not be made is a normal outcome for a background job: the machine is
/// offline, the channel does not exist yet (404), the system has no release record or no
/// release key. It prints one line to stderr, keeps the old `available.json` (recording the
/// time of the attempt in its `attempted_at`) and exits 0, so the timer's unit does not count
/// as failed. A channel that downloads and is refused (signature, withdrawn key, schema, OS,
/// serial) is not that: `available.json` then carries `"channel": {"error": "<one line>"}`,
/// which `notify-user` turns into a notification, and the job still exits 0. A fault of this
/// machine exits 1: unreadable `/etc/os-release`, a release record that exists but is
/// damaged, a damaged release key file, a state folder that cannot be written.
pub fn notice() -> Result<()> {
    use crate::release::{self, KeyFileFault};
    let os = release::os_release()?;
    let installed = match release::installed() {
        Ok(installed) => installed,
        Err(error) => {
            let missing = error
                .root_cause()
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound);
            if missing {
                eprintln!("recupdate: no update check: {error:#}");
                return Ok(());
            }
            return Err(error);
        }
    };
    let path = state_dir().join("available.json");
    let report = match release::load_channel(crate::trust::Need::BestEffort) {
        Ok(channel) => build_report(&os, &installed, &channel),
        Err(error) => {
            if error.downcast_ref::<KeyFileFault>().is_some() {
                return Err(error);
            }
            if release::is_rejected(&error) {
                eprintln!("recupdate: the update channel was refused: {error:#}");
                rejected_report(&os, &installed, &error)
            } else {
                eprintln!("recupdate: could not check for an update: {error:#}");
                // Offline or no channel yet: the old report stays; only the attempt is noted.
                if let Some(mut old) = std::fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                    .filter(Value::is_object)
                {
                    old["attempted_at"] = json!(crate::util::now_rfc3339());
                    let mut text = serde_json::to_string(&old)?;
                    text.push('\n');
                    crate::util::write_atomic(&path, text.as_bytes(), 0o644)?;
                }
                return Ok(());
            }
        }
    };
    let mut text = serde_json::to_string(&report)?;
    text.push('\n');
    crate::util::write_atomic(&path, text.as_bytes(), 0o644)
}
