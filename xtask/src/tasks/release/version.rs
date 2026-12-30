//! The release version check: before an OS release is built or uploaded, its
//! `os_version` must be three plain numbers (`MAJOR.MINOR.PATCH`), must never
//! repeat a version published for that system, and must be higher than its last
//! published version. Published two-part versions such as `1.4` read as
//! `1.4.0`. The full rule is in `docs/release-runbook.md`, section 1.
//!
//! Re-running or resuming the publication of the same serial is accepted when
//! that serial already carries the same version. The check reads the release
//! tags of `LevitateOS/releases`, so a trial folder (`RELEASE_TRY_DIR`) can
//! stand in for GitHub.

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::fmt;

use super::{remote, step};

/// A version read and compared as numbers: `1.10.0` is higher than `1.9.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl Version {
    fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self { major, minor, patch }
    }

    /// A plain number: ASCII digits only, no leading zero unless it is `0`.
    fn number(part: &str) -> Option<u64> {
        if part.is_empty()
            || !part.bytes().all(|b| b.is_ascii_digit())
            || (part.len() > 1 && part.starts_with('0'))
        {
            return None;
        }
        part.parse().ok()
    }

    /// `MAJOR.MINOR.PATCH`, all three plain numbers.
    fn parse_three(text: &str) -> Result<Self, String> {
        let parts: Vec<&str> = text.split('.').collect();
        if parts.len() != 3 {
            return Err(format!("has {} part(s), not three", parts.len()));
        }
        let mut numbers = [0u64; 3];
        for (at, part) in parts.iter().enumerate() {
            numbers[at] = Self::number(part)
                .ok_or_else(|| format!("{:?} is not a plain number", part))?;
        }
        Ok(Self::new(numbers[0], numbers[1], numbers[2]))
    }

    /// A version a published release names: three numbers, or the old two-part
    /// form (`1.4`, read as `1.4.0`).
    fn parse_published(text: &str) -> Result<Self> {
        let parts: Vec<&str> = text.split('.').collect();
        let mut numbers = [0u64; 3];
        match parts.len() {
            2 | 3 => {}
            count => bail!("has {count} part(s), not two or three"),
        }
        for (at, part) in parts.iter().enumerate() {
            numbers[at] = Self::number(part)
                .with_context(|| format!("{:?} is not a plain number", part))?;
        }
        Ok(Self::new(numbers[0], numbers[1], numbers[2]))
    }

    fn next_patch(self) -> Result<Self> {
        let patch = self
            .patch
            .checked_add(1)
            .with_context(|| format!("cannot raise {self} by one patch number"))?;
        Ok(Self::new(self.major, self.minor, patch))
    }
}

/// One release the system has published.
struct Published {
    serial: u64,
    version: String,
    parsed: Version,
}

/// Every published release of `os`, read from the `release.json` of each
/// `<os>-<serial>` tag. A tag without `release.json` (a draft created before
/// its upload) is skipped.
fn published(os: &str) -> Result<Vec<Published>> {
    let prefix = format!("{os}-");
    let mut tags: Vec<(u64, String)> = Vec::new();
    for tag in remote::tags()? {
        let Some(serial) = tag.strip_prefix(&prefix).and_then(|rest| rest.parse::<u64>().ok()) else {
            continue;
        };
        tags.push((serial, tag));
    }
    tags.sort_by_key(|(serial, _)| *serial);
    let read = |(serial, tag): &(u64, String)| -> Result<Option<Published>> {
        let url = format!(
            "https://github.com/{}/releases/download/{tag}/release.json",
            remote::REPO
        );
        let Some(bytes) = remote::fetch_url(&url)? else {
            return Ok(None);
        };
        let manifest: Value = serde_json::from_slice(&bytes)
            .with_context(|| format!("{tag}'s release.json is not JSON"))?;
        let version = manifest["version"]
            .as_str()
            .filter(|version| !version.is_empty())
            .with_context(|| format!("{tag}'s release.json has no version"))?;
        let parsed = Version::parse_published(version)
            .with_context(|| format!("{tag}'s release.json names an invalid version {version:?}"))?;
        Ok(Some(Published {
            serial: *serial,
            version: version.to_owned(),
            parsed,
        }))
    };
    let mut history = Vec::new();
    for item in crate::util::parallel::map(&tags, read) {
        if let Some(entry) = item? {
            history.push(entry);
        }
    }
    Ok(history)
}

/// What to write instead when `raw` is refused, given the last published version.
fn suggestion(last: Option<Version>, raw: &str) -> String {
    if let Some(last) = last {
        // `1.5` is only missing its last number; use 1.5.0 if that is already a new version.
        let parts: Vec<&str> = raw.split('.').collect();
        if parts.len() == 2
            && let (Some(major), Some(minor)) = (Version::number(parts[0]), Version::number(parts[1]))
        {
            let three = Version::new(major, minor, 0);
            if three > last {
                return three.to_string();
            }
        }
        if let Ok(next) = last.next_patch() {
            return next.to_string();
        }
    } else {
        let parts: Vec<&str> = raw.split('.').collect();
        if parts.len() == 2
            && let (Some(major), Some(minor)) = (Version::number(parts[0]), Version::number(parts[1]))
        {
            return Version::new(major, minor, 0).to_string();
        }
    }
    "1.0.0".to_owned()
}

/// Check `os_version` and `release_serial` for `os` against the versions it
/// has published. Errors name what is wrong and which version to use instead.
pub fn check(os: &str, os_name: &str, serial: u64, version: &str) -> Result<()> {
    let history = published(os)?;
    if let Some(existing) = history.iter().find(|published| published.serial == serial) {
        ensure!(
            existing.version == version,
            "release {os}-{serial} already names os_version {}; it cannot use {version}. Use {} for this \
             release serial, or raise release_serial in distro/variants/.../distro.toml for a new version",
            existing.version,
            existing.version
        );
        eprintln!(
            "[info] release {os}-{serial} already carries os_version {}; resuming it",
            existing.version
        );
        return Ok(());
    }

    let last = history
        .iter()
        .max_by(|a, b| a.parsed.cmp(&b.parsed).then(a.serial.cmp(&b.serial)));
    let parsed = match Version::parse_three(version) {
        Ok(parsed) => parsed,
        Err(why) => {
            let instead = suggestion(last.map(|published| published.parsed), version);
            bail!(
                "os_version {version:?} for {os_name} {why}: it must be three plain numbers, MAJOR.MINOR.PATCH; \
                 use {instead}. Rule: docs/release-runbook.md, section 1"
            );
        }
    };
    if let Some(same) = history.iter().find(|published| published.parsed == parsed) {
        let instead = match last {
            Some(last) => last.parsed.next_patch()?.to_string(),
            None => suggestion(None, version),
        };
        bail!(
            "os_version {version} for {os_name} is already published: release {os}-{} carries {}; a published \
             version is never used again for that system. Use {instead}. Rule: docs/release-runbook.md, section 1",
            same.serial,
            same.version
        );
    }
    if let Some(last) = last
        && parsed <= last.parsed
    {
        let instead = last.parsed.next_patch()?.to_string();
        bail!(
            "os_version {version} for {os_name} is not higher than its last published version {}, release {os}-{}; \
             use {instead}. Rule: docs/release-runbook.md, section 1",
            last.version,
            last.serial
        );
    }
    Ok(())
}

/// `cargo xtask release check-version DISTRO`: the same check `build release`
/// and `release publish` run, for one variant in this checkout.
pub fn run(args: &[String]) -> Result<()> {
    let (positional, _) = super::parse(args, &[], &[])?;
    ensure!(
        positional.len() == 1,
        "check-version needs one distro id\n\n{}",
        super::USAGE
    );
    let root = crate::util::repo::repo_root()?;
    let variant = distro_contract::load(&root, &positional[0])
        .with_context(|| format!("{} is not a distro variant under distro/variants", positional[0]))?;
    let identity = &variant.contract.identity;
    step(
        "version",
        check(
            &identity.os_id,
            &identity.os_name,
            identity.release_serial,
            &identity.os_version,
        ),
    );
    println!(
        "[ok] version: {} {} (serial {})",
        identity.os_id, identity.os_version, identity.release_serial
    );
    Ok(())
}
