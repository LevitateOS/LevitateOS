//! `recupdate notify-user`: one desktop notification per new serial per user, one per new
//! channel warning (a stale channel or a refused one), and one per program the after-update
//! check of a new release found broken (`recupdate after-update`).

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn memory_dir() -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("recupdate")
}

fn memory_file() -> PathBuf {
    memory_dir().join("last-notified")
}

/// The last channel warning this user was shown (its reason, or the refusal's text).
fn warning_memory_file() -> PathBuf {
    memory_dir().join("last-warning")
}

/// One notification per new stale reason or channel error in the report.
fn warn(report: &serde_json::Value) -> Result<()> {
    let channel = &report["channel"];
    let (key, title, body) = if let Some(error) = channel["error"].as_str() {
        (
            format!("error: {error}"),
            "The update channel could not be verified".to_owned(),
            format!(
                "{error}. Updates are not shown until this is solved; see {}",
                crate::trust::CHANNEL_HELP_URL
            ),
        )
    } else if let Some(reason) = channel["stale"]["reason"].as_str() {
        (
            format!("stale: {reason}"),
            "The update channel is out of date".to_owned(),
            channel["stale"]["message"]
                .as_str()
                .unwrap_or(reason)
                .to_owned(),
        )
    } else {
        return Ok(());
    };
    let memory = warning_memory_file();
    if fs::read_to_string(&memory).ok().as_deref().map(str::trim) == Some(key.as_str()) {
        return Ok(());
    }
    send(&title, &body)?;
    fs::create_dir_all(memory_dir())?;
    fs::write(&memory, format!("{key}\n"))
        .with_context(|| format!("writing {}", memory.display()))?;
    Ok(())
}

/// Quote a string as a GVariant text literal.
fn gv(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The serial whose after-update notices this user was shown.
fn after_update_memory_file() -> PathBuf {
    memory_dir().join("after-update-notified")
}

/// One notification per entry of the after-update check of a release this user has not seen
/// (`recupdate after-update`): a program that needs a library the new base no longer has. Only
/// a report of the installed serial is shown, and the release counts as seen only when at least
/// one notification was shown.
fn after_update() -> Result<()> {
    let Some(report) = crate::after_update::read_report() else {
        return Ok(());
    };
    // A report left from an earlier release (the check of this one has not run yet) is not shown.
    if report.entries.is_empty() || report.serial != crate::release::installed()?.serial {
        return Ok(());
    }
    let memory = after_update_memory_file();
    if fs::read_to_string(&memory)
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        == Some(report.serial)
    {
        return Ok(());
    }
    let mut shown = 0;
    for entry in &report.entries {
        match send(&format!("'{}' needs attention after the update", entry.package), &entry.message()) {
            Ok(()) => shown += 1,
            Err(error) => eprintln!("recupdate: notify-user: the notice for '{}' was not shown: {error:#}", entry.package),
        }
    }
    // Nothing shown (no notification service in this session): the next session tries again.
    if shown == 0 {
        return Ok(());
    }
    fs::create_dir_all(memory_dir())?;
    fs::write(&memory, format!("{}\n", report.serial))
        .with_context(|| format!("writing {}", memory.display()))?;
    Ok(())
}

pub fn run() -> Result<()> {
    // One failed notification must not stop the others: log it and carry on.
    if let Err(error) = after_update() {
        eprintln!("recupdate: notify-user: the after-update notices were not shown: {error:#}");
    }
    let path = crate::check::state_dir().join("available.json");
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return Ok(()), // no check has run yet
    };
    let report: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("{} is not JSON", path.display()))?;
    if let Err(error) = warn(&report) {
        eprintln!("recupdate: notify-user: the channel warning was not shown: {error:#}");
    }
    let Some(available) = report["available"].as_object() else {
        return Ok(());
    };
    let serial = available
        .get("serial")
        .and_then(|s| s.as_u64())
        .context("available.json has no serial")?;
    let version = available
        .get("version")
        .and_then(|s| s.as_str())
        .unwrap_or("");

    let memory = memory_file();
    if fs::read_to_string(&memory)
        .ok()
        .and_then(|t| t.trim().parse::<u64>().ok())
        == Some(serial)
    {
        return Ok(());
    }

    let name = crate::release::os_release()
        .map(|o| o.name)
        .unwrap_or_else(|_| "The system".into());
    let title = format!("{name} {version} is available");
    // The A/B marker decides, never whether /usr/bin/recab exists: every base carries it.
    let body = if crate::boot::ab_fact().ok().flatten().is_some() {
        "Open the Recab app to update."
    } else {
        "Open the updater to update."
    };
    send(&title, body)?;
    if let Some(dir) = memory.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&memory, format!("{serial}\n"))
        .with_context(|| format!("writing {}", memory.display()))?;
    Ok(())
}

fn send(title: &str, body: &str) -> Result<()> {
    let status = if crate::util::which("notify-send").is_some() {
        Command::new("notify-send")
            .args([
                "-a",
                "recupdate",
                "-i",
                "system-software-update",
                title,
                body,
            ])
            .status()
    } else if crate::util::which("gdbus").is_some() {
        Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.Notifications",
                "--object-path",
                "/org/freedesktop/Notifications",
                "--method",
                "org.freedesktop.Notifications.Notify",
                "recupdate",
                "0",
                "system-software-update",
                &gv(title),
                &gv(body),
                "[]",
                "{}",
                "-1",
            ])
            .stdout(std::process::Stdio::null())
            .status()
    } else {
        bail!("neither notify-send nor gdbus is installed; cannot show the notification");
    };
    let status = status.context("running the notification program")?;
    if !status.success() {
        bail!("the notification program failed ({status})");
    }
    Ok(())
}
