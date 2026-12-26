//! The one-time move from firewalld: what its settings let in goes into the
//! file. What has no counterpart is listed for the AI or the person.
//!
//! Nothing opens that firewalld refused, and nobody who could sign in over SSH
//! is locked out. Where a rule cannot be said in the file, both cannot hold;
//! then SSH stays open and everything else closed.

mod known;
mod openings;
mod region;
mod rules;
mod settings;
mod xml;

use std::fs;
use std::io;
use std::path::PathBuf;

use anyhow::{anyhow, Context};

use crate::answer::clean;
use crate::file;
use crate::opening::{covered, Opening};
use crate::paths::paths;

/// The service whose replies the fixed rules let in.
const FIXED: &str = "dhcpv6-client";

/// One line for each thing that was left.
pub fn left_path() -> PathBuf {
    paths().state_dir.join("left-from-firewalld.txt")
}

/// Beside the file, so that it is one of the settings in /etc: when those are
/// put back to before the move, it is gone too, and the move is made again.
fn done_path() -> PathBuf {
    paths()
        .config
        .with_file_name("recfirewall.firewalld-taken-over")
}

/// Why the move is not made yet, for this start only.
fn waiting_path() -> PathBuf {
    paths().run_dir.join("firewalld-waits.txt")
}

fn lines(path: PathBuf) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| clean(line.trim()))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// What somebody still has to look at.
pub fn left() -> Vec<String> {
    lines(left_path())
}

/// Why nothing was taken over yet.
pub fn waiting() -> Vec<String> {
    lines(waiting_path())
}

/// Whether /etc shows the computer's own settings. recab can start it with
/// temporary ones, or with those of the root alone.
pub fn own_settings() -> bool {
    let word = fs::read_to_string("/run/recab/settings").unwrap_or_default();
    !matches!(
        word.lines().next().map(str::trim),
        Some("temporary" | "locked")
    )
}

/// Once, at the first start that shows the computer's own settings.
pub fn take_over() -> anyhow::Result<()> {
    let _ = fs::remove_file(waiting_path());
    let result = if own_settings() {
        move_settings()
    } else if fs::exists(left_path())? || fs::exists(done_path())? {
        Ok(())
    } else {
        wait("This start does not show the computer's own settings in /etc. If firewalld had some, they are taken over at the next start that does")
    };
    if let Err(error) = &result {
        wait(&format!("The settings of firewalld were not taken over: {error:#}. The next start tries it again. Until then what {} says holds", paths().config.display()))?;
    }
    result
}

fn wait(line: &str) -> anyhow::Result<()> {
    fs::write(waiting_path(), format!("{}\n", clean(line)))?;
    Ok(())
}

fn move_settings() -> anyhow::Result<()> {
    if fs::exists(done_path())? {
        return Ok(());
    }
    // An empty one: there was nothing to take over at the first start.
    let before = match fs::read_to_string(left_path()) {
        Ok(text) if text.trim().is_empty() => return Ok(()),
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };
    let there = fs::exists(&paths().firewalld_etc)?
        || settings::connections()?.iter().any(|c| c.zone.is_some());
    if !there {
        if !before {
            file::write(&left_path(), "")?;
        }
        return Ok(());
    }

    let mut left = Vec::new();
    let had = if before { crate::hold::last() } else { None };
    let taken = settings::Settings::read().and_then(|settings| openings::openings(&settings));
    match taken {
        Ok((taken, lines)) => {
            left.extend(lines);
            put(&taken)?;
        }
        Err(error) => match error.downcast::<settings::Stock>() {
            // The same as firewalld did: its standard settings let in what
            // the file we ship lets in.
            Ok(settings::Stock(what)) => {
                put(&shipped()?)?;
                left.push(format!(
                "Everything: {what}. firewalld could not use its settings either, and let in only what it does as it comes, such as SSH. That is open. Open what else is wanted"
            ))
            }
            Err(error) => return Err(error),
        },
    }
    if before {
        let mut line = "The settings in /etc were put back to before recfirewall, so what was open in firewalld was taken over again".to_owned();
        let now = file::read_text(&paths().config)
            .and_then(|text| file::parse(&text))
            .unwrap_or_default();
        let gone: Vec<String> = had
            .unwrap_or_default()
            .iter()
            .filter(|o| !covered(&now, &o.port, &o.from))
            .map(|o| format!("{} to {} ({})", o.port, o.from.words(), o.why))
            .collect();
        if !gone.is_empty() {
            line += &format!(". Open until then, and not any more: {}", gone.join("; "));
        }
        left.insert(0, line);
    }
    let mut text = format!(
        "# Taken over from firewalld on {}. What was not, and what to know about it, is\n# listed here, and `recfirewall state` shows it. Delete a line when it is dealt with.\n",
        crate::change::today()
    );
    for line in &left {
        text += &format!("{}\n", clean(line));
    }
    file::write(&left_path(), &text)?;
    // The last step: with it, the move is done.
    file::write(
        &done_path(),
        "# The open ports of firewalld were taken over into recfirewall.toml. While this\n# file is here, that does not happen again.\n",
    )?;
    Ok(())
}

fn shipped() -> anyhow::Result<Vec<Opening>> {
    file::parse(file::SHIPPED).map_err(|mistake| anyhow!(mistake.what))
}

/// Writes the openings into the file. An opening we ship that was closed in
/// firewalld goes: nothing opens that was closed before.
fn put(taken: &[Opening]) -> anyhow::Result<()> {
    let path = &paths().config;
    let shipped = shipped()?;
    let before = match file::read_text(path) {
        Ok(text) => text,
        Err(_) if !fs::exists(path)? => file::SHIPPED.to_owned(),
        Err(mistake) => return Err(anyhow!(mistake.sentence())),
    };
    let openings = match file::parse(&before) {
        Ok(openings) => openings,
        // Not done, then: the next start has another try.
        Err(mistake) => return Err(anyhow!(mistake.sentence())),
    };
    let closed = |opening: &Opening| {
        shipped.contains(opening) && !covered(taken, &opening.port, &opening.from)
    };
    let text = |result: file::Read<String>| result.map_err(|mistake| anyhow!(mistake.what));
    let mut after = text(file::without(&before, &|index| {
        openings.get(index).is_some_and(closed)
    }))?;
    let mut now = file::parse(&after).map_err(|mistake| anyhow!(mistake.what))?;
    for opening in taken {
        if !covered(&now, &opening.port, &opening.from) {
            after = text(file::with(&after, opening))?;
            now.push(opening.clone());
        }
    }
    if after != before || !fs::exists(path)? {
        file::write(path, &after)
            .with_context(|| format!("{} cannot be written", path.display()))?;
    }
    Ok(())
}
