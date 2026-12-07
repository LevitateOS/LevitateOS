//! Which signatures count: the release keys with their roles, the list of withdrawn keys, and
//! how fresh the channel is. Design: docs/release-engineering.md section 2 and
//! docs/production-readiness-designs/02-release-key-and-channel-trust.md (sections 1, 5-7).
//!
//! - A key's role is in its file name: `<name>.root.pub` is a root key, any other `<name>.pub` a
//!   release key. Both sign releases and channels; only a root key signs the revocation list.
//! - The withdrawn (revoked) keys are the union of three lists, each `revoked.json` with a
//!   one-or-more-line `.sig` that a root key must verify: the floor in the key folder (shipped
//!   with the base), the last accepted list remembered in the state folder, and the list
//!   fetched now from `channels/revoked.json`. An entry that names a root key is ignored.
//! - A `.sig` holds one base64 signature per line; it verifies when one line verifies with a
//!   trusted key that is not withdrawn.

use anyhow::{bail, Context, Result};
use base64::Engine;
use ring::signature::{UnparsedPublicKey, ED25519};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

use crate::release::{KeyFileFault, CHANNEL_FILE_LIMIT, DEFAULT_KEYS_DIR};

pub const REVOCATION_FILE: &str = "revoked.json";
pub const DEFAULT_REVOCATION_URL: &str =
    "https://raw.githubusercontent.com/LevitateOS/releases/main/channels/revoked.json";
/// Per OS: the newest `issued` of a channel this machine accepted, and its signer.
const CHANNEL_SEEN: &str = "channel-seen.json";
/// Where the user reads what a stale channel means and how to check the current release.
pub const CHANNEL_HELP_URL: &str = "https://levitateos.org/security/channel";
/// How far in the future an `issued` date may be before it counts as the clock's fault.
const CLOCK_SLACK_SECS: i64 = 86_400;

// ------------------------------------------------------------------ overrides

/// The two overrides of the trust rules, from the command line or the environment (the
/// environment reaches recupdate through an older recab, which cannot pass new flags).
#[derive(Default, Clone)]
pub struct Overrides {
    /// Go on when the online list of withdrawn keys could not be checked.
    pub skip_revocation_check: bool,
    /// Accept signatures of this one withdrawn key.
    pub trust_revoked_key: Option<String>,
}

static OVERRIDES: std::sync::OnceLock<Overrides> = std::sync::OnceLock::new();

/// Record the command line's overrides; the environment adds to them.
pub fn set_overrides(skip_revocation_check: bool, trust_revoked_key: Option<String>) {
    let env_skip = std::env::var("RECUPDATE_SKIP_REVOCATION_CHECK")
        .is_ok_and(|v| !v.is_empty() && v != "0");
    let env_trust = std::env::var("RECUPDATE_TRUST_REVOKED_KEY")
        .ok()
        .filter(|v| !v.is_empty());
    let _ = OVERRIDES.set(Overrides {
        skip_revocation_check: skip_revocation_check || env_skip,
        trust_revoked_key: trust_revoked_key.or(env_trust),
    });
}

fn overrides() -> Overrides {
    OVERRIDES.get().cloned().unwrap_or_default()
}

// ------------------------------------------------------------------ keys

/// A trusted public key from the key folder.
#[derive(Clone)]
pub struct TrustedKey {
    /// The file name without `.pub` (`2026-11`, `2026-12.root`).
    pub name: String,
    pub root: bool,
    pub raw: [u8; 32],
}

impl TrustedKey {
    fn verifies(&self, bytes: &[u8], sig: &[u8; 64]) -> bool {
        UnparsedPublicKey::new(&ED25519, self.raw)
            .verify(bytes, sig)
            .is_ok()
    }
}

pub fn keys_dir() -> PathBuf {
    crate::util::env_path("RECUPDATE_KEYS_DIR", DEFAULT_KEYS_DIR)
}

fn decode_b64(text: &[u8]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(text).context("not text")?;
    base64::engine::general_purpose::STANDARD
        .decode(text.trim())
        .context("not valid base64")
}

/// Every `*.pub` of the key folder, sorted by name; none is an error.
pub fn keys() -> Result<Vec<TrustedKey>> {
    let dir = keys_dir();
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .with_context(|| format!("cannot read the key folder {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "pub"))
        .collect();
    paths.sort();
    let mut keys = Vec::new();
    for path in &paths {
        let raw = fs::read(path)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| decode_b64(&bytes))
            .with_context(|| format!("key {}", path.display()))
            .context(KeyFileFault)?;
        let raw: [u8; 32] = raw.try_into().map_err(|_| {
            anyhow::anyhow!("key {} is not 32 bytes", path.display()).context(KeyFileFault)
        })?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".pub"))
            .unwrap_or_default()
            .to_string();
        keys.push(TrustedKey {
            root: name.ends_with(".root"),
            name,
            raw,
        });
    }
    anyhow::ensure!(
        !keys.is_empty(),
        "no release key (*.pub) in {}; refusing to trust any release",
        dir.display()
    );
    Ok(keys)
}

/// The lines of a `.sig` file, each a 64-byte signature. Lines that are not one are skipped;
/// none at all is an error.
fn signature_lines(sig_text: &[u8], sig_what: &str) -> Result<Vec<[u8; 64]>> {
    let text = std::str::from_utf8(sig_text)
        .with_context(|| format!("signature {sig_what} is not text"))?;
    let mut lines = Vec::new();
    let mut bad = None;
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match base64::engine::general_purpose::STANDARD.decode(line) {
            Ok(raw) => match <[u8; 64]>::try_from(raw) {
                Ok(sig) => lines.push(sig),
                Err(_) => bad = Some("is not 64 bytes"),
            },
            Err(_) => bad = Some("is not valid base64"),
        }
    }
    if lines.is_empty() {
        bail!("signature {sig_what} {}", bad.unwrap_or("is empty"));
    }
    Ok(lines)
}

// ------------------------------------------------------------------ revocation

#[derive(Deserialize, Clone)]
struct RevocationFile {
    schema: u32,
    serial: u64,
    #[serde(default)]
    date: String,
    #[serde(default)]
    revoked: Vec<RevokedEntry>,
}

#[derive(Deserialize, Clone)]
struct RevokedEntry {
    name: String,
    key: String,
    #[serde(default)]
    reason: String,
}

/// One withdrawn key in effect.
#[derive(Clone)]
pub struct Withdrawn {
    pub name: String,
    pub raw: [u8; 32],
    pub reason: String,
    /// The date of the list that names it.
    pub date: String,
}

/// How a command needs the online list of withdrawn keys.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// `apply` and `fetch`: the online list must be checked, or the override given.
    Required,
    /// `check`, `notice` and `fetch-parts` over the network: try it, go on without it.
    BestEffort,
    /// `fetch-parts --from` and a resumed apply: the floor and the remembered list only.
    Offline,
}

/// The withdrawn keys in effect for this run, and how they were found.
pub struct Trust {
    pub keys: Vec<TrustedKey>,
    pub withdrawn: Vec<Withdrawn>,
    /// The online list was fetched and accepted (or there is none and this machine never knew
    /// one).
    pub checked: bool,
    /// Why the online check was not made, when it was not.
    pub unchecked_reason: Option<String>,
    /// The date of the newest list in use, or "none".
    pub list_date: String,
    /// Lists that were ignored, and why (for the report and the messages).
    pub notes: Vec<String>,
}

impl Trust {
    pub fn revocations(&self) -> &'static str {
        if self.checked {
            "checked"
        } else {
            "unchecked"
        }
    }

    fn withdrawn(&self, key: &TrustedKey) -> Option<&Withdrawn> {
        self.withdrawn.iter().find(|w| w.raw == key.raw)
    }

    pub fn is_withdrawn(&self, name: &str) -> bool {
        self.withdrawn.iter().any(|w| w.name == name)
            || self
                .keys
                .iter()
                .any(|k| k.name == name && self.withdrawn(k).is_some())
    }

    /// The line that says which list a run used.
    pub fn list_line(&self) -> String {
        format!(
            "checked against the list of withdrawn release keys dated {}",
            self.list_date
        )
    }

    /// Check a signature file over `bytes`: one line must verify with a trusted key that is
    /// not withdrawn (or with the one withdrawn key the override names, with a warning).
    /// Returns the signer's name.
    pub fn verify(&self, bytes: &[u8], sig_text: &[u8], what: &str, sig_what: &str) -> Result<String> {
        let lines = signature_lines(sig_text, sig_what)?;
        let trusted_override = overrides().trust_revoked_key;
        let mut revoked_hit: Option<&Withdrawn> = None;
        for sig in &lines {
            for key in &self.keys {
                if !key.verifies(bytes, sig) {
                    continue;
                }
                match self.withdrawn(key) {
                    None => return Ok(key.name.clone()),
                    Some(w) if trusted_override.as_deref() == Some(key.name.as_str()) => {
                        eprintln!(
                            "recupdate: warning: {what} is signed by the withdrawn release key {} \
                             (withdrawn on {}: {}); accepted because of --trust-revoked-key {}",
                            key.name, w.date, w.reason, key.name
                        );
                        return Ok(key.name.clone());
                    }
                    Some(w) => revoked_hit = Some(w),
                }
            }
        }
        if let Some(w) = revoked_hit {
            bail!(
                "{what} is signed by the release key {name}, which was withdrawn on {date} ({reason}). \
                 Download a current ISO, or run `recupdate fetch` again to get the re-signed release. \
                 If you are sure this file is genuine, pass --trust-revoked-key {name} (or set \
                 RECUPDATE_TRUST_REVOKED_KEY={name}).",
                name = w.name,
                date = w.date,
                reason = if w.reason.is_empty() { "no reason given" } else { &w.reason },
            );
        }
        bail!("the signature of {what} matches none of the release keys; refusing it");
    }
}

pub fn revocation_url() -> String {
    std::env::var("RECUPDATE_REVOCATION_URL")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| DEFAULT_REVOCATION_URL.to_owned())
}

/// Verify a revocation list against the root keys alone and parse it. `Err` carries why it
/// does not count; `Ok(None)` never happens.
fn verify_list(keys: &[TrustedKey], bytes: &[u8], sig: &[u8], what: &str) -> Result<RevocationFile> {
    let lines = signature_lines(sig, &format!("{what}.sig"))?;
    let by_root = lines
        .iter()
        .any(|s| keys.iter().any(|k| k.root && k.verifies(bytes, s)));
    if !by_root {
        let by_release = lines
            .iter()
            .any(|s| keys.iter().any(|k| !k.root && k.verifies(bytes, s)));
        if by_release {
            bail!("{what} is signed by a release key, and only a root key may sign the list of withdrawn keys");
        }
        bail!("the signature of {what} matches no root key");
    }
    let list: RevocationFile =
        serde_json::from_slice(bytes).with_context(|| format!("{what} is not a list of withdrawn keys"))?;
    anyhow::ensure!(
        list.schema == 1,
        "{what} has schema {}, this recupdate understands schema 1",
        list.schema
    );
    Ok(list)
}

fn read_pair(dir: &Path) -> Result<Option<(Vec<u8>, Vec<u8>)>> {
    let path = dir.join(REVOCATION_FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let sig_path = dir.join(format!("{REVOCATION_FILE}.sig"));
    let sig = fs::read(&sig_path).with_context(|| format!("reading {}", sig_path.display()))?;
    Ok(Some((bytes, sig)))
}

/// Build the trust of this run: the keys and the withdrawn keys, checking the online list as
/// `need` says. With [`Need::Required`], a check that could not be made is an error unless
/// the override is given.
pub fn load(need: Need) -> Result<Trust> {
    let keys = keys()?;
    let mut notes = Vec::new();
    let mut lists: Vec<RevocationFile> = Vec::new();

    // The floor shipped with the base: a damaged one is a fault of this machine.
    let dir = keys_dir();
    let floor = match read_pair(&dir) {
        Ok(Some((bytes, sig))) => Some(
            verify_list(&keys, &bytes, &sig, &dir.join(REVOCATION_FILE).display().to_string())
                .context(KeyFileFault)?,
        ),
        Ok(None) => None,
        Err(error) => return Err(error.context(KeyFileFault)),
    };

    // The list this machine accepted last.
    let state = crate::check::state_dir();
    let remembered_path = state.join(REVOCATION_FILE);
    let remembered = match read_pair(&state) {
        Ok(Some((bytes, sig))) => {
            match verify_list(&keys, &bytes, &sig, &remembered_path.display().to_string()) {
                Ok(list) => Some(list),
                Err(error) => {
                    notes.push(format!("ignored the remembered list: {error:#}"));
                    None
                }
            }
        }
        Ok(None) => None,
        Err(error) => {
            notes.push(format!("ignored the remembered list: {error:#}"));
            None
        }
    };

    let mut checked = false;
    let mut unchecked_reason = None;
    if need == Need::Offline {
        unchecked_reason = Some("not checked online on this path".to_owned());
    } else if !keys.iter().any(|k| k.root) {
        // Only a root key can make a list count, so no published list can apply here.
        checked = true;
        notes.push(
            "this base carries no root key, so no list of withdrawn keys can apply to it".to_owned(),
        );
    } else {
        let url = revocation_url();
        let fetched = crate::net::get_bounded(&url, CHANNEL_FILE_LIMIT).and_then(|bytes| {
            let sig = crate::net::get_bounded(&format!("{url}.sig"), CHANNEL_FILE_LIMIT)?;
            Ok((bytes, sig))
        });
        match fetched {
            Ok((bytes, sig)) => match verify_list(&keys, &bytes, &sig, &url) {
                Ok(list) => {
                    let known = remembered.as_ref().map(|r| r.serial).unwrap_or(0);
                    if remembered.is_some() && list.serial < known {
                        let reason = format!(
                            "{url} has serial {}, lower than the list this computer accepted before (serial {known}); it was ignored",
                            list.serial
                        );
                        notes.push(reason.clone());
                        unchecked_reason = Some(reason);
                    } else {
                        if remembered.is_none() || list.serial > known {
                            // Remembered before any channel is verified with it.
                            let saved = crate::util::write_atomic(&remembered_path, &bytes, 0o644)
                                .and_then(|()| {
                                    crate::util::write_atomic(
                                        &state.join(format!("{REVOCATION_FILE}.sig")),
                                        &sig,
                                        0o644,
                                    )
                                });
                            if let Err(error) = saved {
                                // An unprivileged `check` cannot write the state folder; the
                                // list still counts for this run.
                                notes.push(format!("the fetched list was not remembered: {error:#}"));
                            }
                        }
                        checked = true;
                        lists.push(list);
                    }
                }
                Err(error) => {
                    let reason = format!("{error:#}");
                    notes.push(format!("ignored the published list: {reason}"));
                    unchecked_reason = Some(reason);
                }
            },
            Err(error) => {
                let not_found = matches!(
                    crate::net::net_error(&error),
                    Some(crate::net::NetError::Status { code: 404, .. })
                );
                if not_found && floor.is_none() && remembered.is_none() {
                    // This machine never knew a list, and none is published.
                    checked = true;
                } else if not_found {
                    unchecked_reason = Some(format!(
                        "{url} is missing (HTTP 404), but this computer knows a list of withdrawn keys, so the published one was removed"
                    ));
                } else {
                    unchecked_reason = Some(format!("{error:#}"));
                }
            }
        }
    }
    lists.extend(floor);
    lists.extend(remembered);

    // The union of the lists' entries; root keys are never withdrawn by a list.
    let mut withdrawn: Vec<Withdrawn> = Vec::new();
    for list in &lists {
        for entry in &list.revoked {
            let raw = match decode_b64(entry.key.as_bytes()).ok().and_then(|r| <[u8; 32]>::try_from(r).ok()) {
                Some(raw) => raw,
                None => {
                    notes.push(format!("ignored the entry {} of a list: its key is not a 32-byte key", entry.name));
                    continue;
                }
            };
            if entry.name.ends_with(".root") || keys.iter().any(|k| k.root && k.raw == raw) {
                notes.push(format!(
                    "ignored the entry {}: a root key is changed only through a release",
                    entry.name
                ));
                continue;
            }
            if !withdrawn.iter().any(|w| w.raw == raw) {
                withdrawn.push(Withdrawn {
                    name: entry.name.clone(),
                    raw,
                    reason: entry.reason.clone(),
                    date: if list.date.is_empty() { "an undated list".into() } else { list.date.clone() },
                });
            }
        }
    }
    let list_date = lists
        .iter()
        .max_by_key(|l| l.serial)
        .map(|l| if l.date.is_empty() { format!("serial {}", l.serial) } else { l.date.clone() })
        .unwrap_or_else(|| "none (no list known)".to_owned());

    let trust = Trust {
        keys,
        withdrawn,
        checked,
        unchecked_reason,
        list_date,
        notes,
    };
    if need == Need::Required && !trust.checked {
        let reason = trust.unchecked_reason.clone().unwrap_or_default();
        if overrides().skip_revocation_check {
            eprintln!(
                "recupdate: warning: could not check the list of withdrawn release keys ({reason}); \
                 going on with the list this computer last saw ({}) because of the override",
                trust.list_date
            );
        } else {
            bail!(
                "could not check the list of withdrawn release keys ({reason}); connect to the network \
                 and run this again, or pass --skip-revocation-check (or set \
                 RECUPDATE_SKIP_REVOCATION_CHECK=1) to go on with the list this computer last saw ({})",
                trust.list_date
            );
        }
    }
    Ok(trust)
}

// ------------------------------------------------------------------ freshness

/// The `channel` object of a channel file (only `stable.json` carries it).
#[derive(Deserialize, Clone)]
pub struct ChannelInfo {
    #[serde(default)]
    pub issued: String,
    #[serde(default)]
    pub expires: String,
}

/// Why the channel looks out of date. A warning, never a refusal.
#[derive(Clone)]
pub struct Stale {
    pub reason: String,
    pub since: Option<String>,
    /// The text the user reads.
    pub message: String,
}

pub struct Freshness {
    pub issued: Option<String>,
    pub expires: Option<String>,
    pub signer: String,
    pub stale: Option<Stale>,
}

impl Freshness {
    pub fn to_json(&self) -> Value {
        json!({
            "issued": self.issued,
            "expires": self.expires,
            "signer": self.signer,
            "stale": self.stale.as_ref().map(|s| json!({
                "reason": s.reason,
                "since": s.since,
                "message": s.message,
            })),
        })
    }
}

fn stale_message(reason: &str, issued: Option<i64>, expires: Option<i64>, expired: bool) -> String {
    let tail = format!(
        "Newer releases may be hidden from this computer. If this computer's clock is wrong, fix it first. \
         Otherwise see {CHANNEL_HELP_URL} for the current release and how to check it."
    );
    match (expired, issued, expires) {
        (true, Some(issued), Some(expires)) => format!(
            "The update channel was last signed on {} and expired on {}. {tail}",
            crate::util::human_date(issued),
            crate::util::human_date(expires)
        ),
        _ => format!("The update channel may be out of date: {reason}. {tail}"),
    }
}

fn seen_path() -> PathBuf {
    crate::check::state_dir().join(CHANNEL_SEEN)
}

/// How fresh a channel accepted from `signer` is, remembering its `issued` when it moves the
/// remembered value forward and is not ahead of this computer's clock.
pub fn freshness(os: &str, channel: Option<&ChannelInfo>, signer: &str, trust: &Trust) -> Freshness {
    let now = crate::util::now_secs();
    let mut out = Freshness {
        issued: channel.map(|c| c.issued.clone()).filter(|s| !s.is_empty()),
        expires: channel.map(|c| c.expires.clone()).filter(|s| !s.is_empty()),
        signer: signer.to_owned(),
        stale: None,
    };
    let stale = |reason: String, since: Option<String>, issued, expires, expired| Stale {
        message: stale_message(&reason, issued, expires, expired),
        reason,
        since,
    };
    let Some(channel) = channel else {
        out.stale = Some(stale("the channel carries no expiry date".into(), None, None, None, false));
        return out;
    };
    let (Some(issued), Some(expires)) = (
        crate::util::parse_rfc3339(&channel.issued),
        crate::util::parse_rfc3339(&channel.expires),
    ) else {
        out.stale = Some(stale(
            format!(
                "the channel's dates cannot be read (issued {:?}, expires {:?})",
                channel.issued, channel.expires
            ),
            None,
            None,
            None,
            false,
        ));
        return out;
    };

    let path = seen_path();
    let mut seen: Value = fs::read(&path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    // A remembered value whose signer is withdrawn now is dropped.
    if seen[os]["signer"].as_str().is_some_and(|s| trust.is_withdrawn(s)) {
        seen.as_object_mut().map(|o| o.remove(os));
    }
    let seen_issued = seen[os]["issued"].as_str().map(str::to_owned);
    let seen_secs = seen_issued.as_deref().and_then(crate::util::parse_rfc3339);

    if issued > now + CLOCK_SLACK_SECS {
        out.stale = Some(stale(
            format!(
                "the channel claims to be issued on {}, after this computer's clock",
                channel.issued
            ),
            Some(channel.issued.clone()),
            Some(issued),
            Some(expires),
            false,
        ));
        return out;
    }
    if seen_secs.is_some_and(|s| issued < s) {
        out.stale = Some(stale(
            format!(
                "this computer saw a newer channel, issued {}",
                seen_issued.clone().unwrap_or_default()
            ),
            seen_issued.clone(),
            Some(issued),
            Some(expires),
            false,
        ));
    } else {
        if seen_secs.is_none_or(|s| issued > s) {
            seen[os] = json!({ "issued": channel.issued, "signer": signer });
            let mut text = serde_json::to_string(&seen).unwrap_or_default();
            text.push('\n');
            // An unprivileged `check` cannot write the state folder; root runs remember.
            let _ = crate::util::write_atomic(&path, text.as_bytes(), 0o644);
        }
        if now > expires {
            out.stale = Some(stale(
                format!("the channel expired on {}", channel.expires),
                Some(channel.expires.clone()),
                Some(issued),
                Some(expires),
                true,
            ));
        }
    }
    out
}
