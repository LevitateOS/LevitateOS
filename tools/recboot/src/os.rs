//! The OS a root holds, as its os-release says: `ID` names the loader's
//! directory on the ESP (`EFI/<ID>/`), `NAME` the firmware entry.

use anyhow::{bail, Result};
use std::path::Path;

/// `ID` (lower case) and `NAME` (else the ID) of the root at `root`.
#[derive(Debug, Clone)]
pub struct Os {
    pub id: String,
    pub name: String,
}

impl Os {
    pub fn of(root: &Path) -> Result<Self> {
        let Some(text) = target_root::os_release(root)? else {
            bail!("'{}' has no os-release", root.display());
        };
        let value = |key: &str| -> Option<String> {
            text.lines().find_map(|line| {
                let (k, v) = line.split_once('=')?;
                (k.trim() == key).then(|| v.trim().trim_matches(['"', '\'']).to_string())
            })
        };
        let id = value("ID")
            .map(|id| id.to_ascii_lowercase())
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
        let Some(id) = id else {
            bail!("'{}' has no usable os-release ID", root.display());
        };
        let name = value("NAME").filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
        Ok(Self { id, name })
    }
}
