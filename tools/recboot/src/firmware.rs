//! The firmware's boot entries: `Boot####` load options and `BootOrder`
//! under the UEFI global GUID, written from Rust (no `efibootmgr`).
//!
//! An entry of ours is an `EFI_LOAD_OPTION` with `LOAD_OPTION_ACTIVE`, the
//! OS's `NAME` as its description, and the device path
//! `HD(part, GPT, PARTUUID, start, size)/File(\EFI\<ID>\<loader>)/End`, no
//! optional data. The main entry names `systemd-boot<arch>.efi`; a second,
//! `<NAME> (previous boot loader)`, names its `.previous` while that file
//! exists and goes second in `BootOrder`.
//!
//! No entry is ever written for a file that is not on the ESP as a
//! systemd-boot: [`ensure_entries`] checks the file first.

use anyhow::{bail, Context, Result};
use std::path::Path;

use crate::esp::Partition;
use crate::vars::{utf16, utf16_bytes, Efi, GLOBAL_GUID};

const LOAD_OPTION_ACTIVE: u32 = 0x1;
const MEDIA: u8 = 4;
const MEDIA_HARD_DRIVE: u8 = 1;
const MEDIA_FILE_PATH: u8 = 4;
const END: u8 = 0x7f;
const END_ENTIRE: u8 = 0xff;

/// A decoded load option: what recboot needs of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOption {
    pub attributes: u32,
    pub description: String,
    /// The partition GUID of its hard-drive node, lower case.
    pub partuuid: Option<String>,
    /// Its file path (`\EFI\levitateos\systemd-bootx64.efi`).
    pub file: Option<String>,
}

/// A GUID string in the EFI byte order (first three fields little-endian).
fn guid_bytes(text: &str) -> Result<[u8; 16]> {
    let hex: String = text.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 {
        bail!("'{text}' is not a GUID");
    }
    let mut raw = [0u8; 16];
    for (i, byte) in raw.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).with_context(|| format!("'{text}' is not a GUID"))?;
    }
    let mut out = raw;
    out[0..4].copy_from_slice(&[raw[3], raw[2], raw[1], raw[0]]);
    out[4..6].copy_from_slice(&[raw[5], raw[4]]);
    out[6..8].copy_from_slice(&[raw[7], raw[6]]);
    Ok(out)
}

fn guid_text(b: &[u8]) -> String {
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[3], b[2], b[1], b[0], b[5], b[4], b[7], b[6], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

/// The load option for `file` (a path below the ESP, `\` separated) on the
/// partition `esp`.
pub fn encode(esp: &Partition, file: &str, description: &str) -> Result<Vec<u8>> {
    let (Some(number), Some(start), Some(size), Some(partuuid)) =
        (esp.number, esp.start_lba, esp.size_lba, esp.partuuid.as_deref())
    else {
        bail!(
            "'{}' is not a GPT partition sysfs describes, so no firmware entry can name it",
            esp.device.display()
        );
    };
    let mut path = Vec::new();
    // HD(): 42 bytes.
    path.extend([MEDIA, MEDIA_HARD_DRIVE]);
    path.extend(42u16.to_le_bytes());
    path.extend(number.to_le_bytes());
    path.extend(start.to_le_bytes());
    path.extend(size.to_le_bytes());
    path.extend(guid_bytes(partuuid)?);
    path.extend([0x02, 0x02]); // GPT, GUID signature
    // File().
    let name = utf16_bytes(file);
    path.extend([MEDIA, MEDIA_FILE_PATH]);
    path.extend(u16::try_from(4 + name.len())?.to_le_bytes());
    path.extend(name);
    // End.
    path.extend([END, END_ENTIRE, 4, 0]);
    let mut option = LOAD_OPTION_ACTIVE.to_le_bytes().to_vec();
    option.extend(u16::try_from(path.len())?.to_le_bytes());
    option.extend(utf16_bytes(description));
    option.extend(path);
    Ok(option)
}

/// Decode a load option; `None` when it is not one.
pub fn decode(data: &[u8]) -> Option<LoadOption> {
    let attributes = u32::from_le_bytes(data.get(0..4)?.try_into().ok()?);
    let path_len = u16::from_le_bytes(data.get(4..6)?.try_into().ok()?) as usize;
    let mut at = 6;
    let mut units = Vec::new();
    loop {
        let unit = u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?);
        at += 2;
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    let description = String::from_utf16_lossy(&units);
    let path = data.get(at..at + path_len)?;
    let (mut partuuid, mut file) = (None, None);
    let mut node = 0;
    while node + 4 <= path.len() {
        let (kind, sub) = (path[node], path[node + 1]);
        let len = u16::from_le_bytes([path[node + 2], path[node + 3]]) as usize;
        if len < 4 || node + len > path.len() {
            break;
        }
        let body = &path[node + 4..node + len];
        match (kind, sub) {
            (MEDIA, MEDIA_HARD_DRIVE) if body.len() >= 38 && body[37] == 0x02 => {
                partuuid = Some(guid_text(&body[20..36]));
            }
            (MEDIA, MEDIA_FILE_PATH) => {
                let part = utf16(body).ok()?;
                file = Some(match file {
                    None => part,
                    Some(before) => format!("{before}{part}"),
                });
            }
            (END, END_ENTIRE) => break,
            _ => {}
        }
        node += len;
    }
    Some(LoadOption {
        attributes,
        description,
        partuuid,
        file,
    })
}

/// What one entry is for.
#[derive(Debug, Clone)]
pub struct Wanted {
    /// The file below the ESP, with `/` (`EFI/levitateos/systemd-bootx64.efi`).
    pub file: String,
    pub description: String,
}

impl Wanted {
    fn efi_path(&self) -> String {
        format!("\\{}", self.file.replace('/', "\\"))
    }
}

/// The state of the firmware entries after [`ensure_entries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryState {
    /// The entries are written and in order (`changed`: something was written).
    Ok { changed: bool },
    /// The variables cannot be written here; the reason.
    CannotWrite(String),
}

impl EntryState {
    /// `ok` or `cannot-write: <reason>`, for JSON and text.
    pub fn words(&self) -> String {
        match self {
            EntryState::Ok { .. } => "ok".into(),
            EntryState::CannotWrite(why) => format!("cannot-write: {why}"),
        }
    }
}

fn boot_name(number: u16) -> String {
    format!("Boot{number:04X}")
}

fn boot_number(name: &str) -> Option<u16> {
    let hex = name.strip_prefix("Boot")?;
    (hex.len() == 4 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u16::from_str_radix(hex, 16).ok())?
}

/// `BootOrder` as numbers.
pub fn boot_order(efi: &Efi) -> Result<Vec<u16>> {
    Ok(efi
        .read("BootOrder", GLOBAL_GUID)?
        .unwrap_or_default()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .collect())
}

/// Every `Boot####` and its decoded option.
pub fn entries(efi: &Efi) -> Result<Vec<(u16, LoadOption)>> {
    let mut found = Vec::new();
    for name in efi.names(GLOBAL_GUID)? {
        let Some(number) = boot_number(&name) else { continue };
        if let Some(option) = efi.read(&name, GLOBAL_GUID)?.as_deref().and_then(decode) {
            found.push((number, option));
        }
    }
    Ok(found)
}

/// Make the firmware entries match `wanted` (the main entry first, then the
/// previous-loader entry when given), on the ESP `esp`.
///
/// - Each wanted file must be on the ESP as a systemd-boot (checked here):
///   otherwise nothing is written and `BootOrder` is not touched.
/// - An existing entry of ours (`is_ours` decides by its file path; the
///   caller also counts a 1.0 `\EFI\systemd\…` loader that is ours) on this
///   ESP's PARTUUID keeps its number and place and is rewritten; further
///   matches are removed. A file path ending in `.previous` matches the
///   previous entry, anything else the main one. Without a match the lowest
///   free number is taken.
/// - With `first`, the main entry goes first in `BootOrder` and the previous
///   one second; every other entry keeps its order. Without it (installing
///   onto another disk from an installed system) new entries go last.
/// - Writes only what changes.
pub fn ensure_entries(
    efi: &Efi,
    esp: &Partition,
    wanted_main: &Wanted,
    wanted_previous: Option<&Wanted>,
    first: bool,
    is_ours: impl Fn(&str) -> bool,
) -> Result<EntryState> {
    if let Err(why) = efi.can_write() {
        return Ok(EntryState::CannotWrite(why));
    }
    // A firmware entry names a GPT partition; an ESP on an MBR disk (type
    // 0xef) is started through the fallback loader instead.
    if esp.partuuid.is_none() || esp.number.is_none() || esp.start_lba.is_none() || esp.size_lba.is_none() {
        return Ok(EntryState::CannotWrite(format!(
            "'{}' is not a GPT partition sysfs describes (an MBR disk, for example), and a firmware entry can only name a GPT partition",
            esp.device.display()
        )));
    }
    for wanted in std::iter::once(wanted_main).chain(wanted_previous) {
        let path = esp.mount.join(&wanted.file);
        let bytes = std::fs::read(&path).with_context(|| {
            format!("no firmware entry was written: '{}' cannot be read", path.display())
        })?;
        if !crate::pe::is_systemd_boot(&bytes) {
            bail!(
                "no firmware entry was written: '{}' is not a systemd-boot (no .sdmagic section)",
                path.display()
            );
        }
    }
    let partuuid = esp.partuuid.clone().unwrap_or_default();
    let existing = entries(efi)?;
    let mut order = boot_order(efi)?;
    let original_order = order.clone();
    let mine: Vec<(u16, bool)> = existing
        .iter()
        .filter(|(_, o)| o.partuuid.as_deref() == Some(partuuid.as_str()))
        .filter_map(|(n, o)| {
            let file = o.file.as_deref()?;
            is_ours(file).then(|| (*n, file.to_ascii_lowercase().ends_with(".previous")))
        })
        .collect();
    let used: Vec<u16> = existing.iter().map(|(n, _)| *n).collect();
    let mut taken = Vec::new();
    let mut changed = false;
    let mut place = |previous: bool, wanted: Option<&Wanted>, taken: &mut Vec<u16>| -> Result<Option<u16>> {
        let matches: Vec<u16> = mine.iter().filter(|(_, p)| *p == previous).map(|(n, _)| *n).collect();
        // Keep the one earliest in BootOrder, else the lowest number.
        let keep = matches
            .iter()
            .copied()
            .min_by_key(|n| (order.iter().position(|o| o == n).unwrap_or(usize::MAX), *n));
        for extra in matches.iter().filter(|n| Some(**n) != keep || wanted.is_none()) {
            efi.write(&boot_name(*extra), GLOBAL_GUID, None)?;
            order.retain(|o| o != extra);
            changed = true;
        }
        let Some(wanted) = wanted else { return Ok(None) };
        let number = match keep {
            Some(n) => n,
            None => (0..=u16::MAX)
                .find(|n| !used.contains(n) && !taken.contains(n))
                .context("every Boot#### number is taken")?,
        };
        taken.push(number);
        let data = encode(esp, &wanted.efi_path(), &wanted.description)?;
        if efi.read(&boot_name(number), GLOBAL_GUID)?.as_deref() != Some(&data[..]) {
            efi.write(&boot_name(number), GLOBAL_GUID, Some(&data))?;
            changed = true;
        }
        Ok(Some(number))
    };
    let main = place(false, Some(wanted_main), &mut taken)?.expect("main is wanted");
    let previous = place(true, wanted_previous, &mut taken)?;
    if first {
        order.retain(|o| *o != main && Some(*o) != previous);
        let mut front = vec![main];
        front.extend(previous);
        front.extend(order);
        order = front;
    } else {
        for n in std::iter::once(main).chain(previous) {
            if !order.contains(&n) {
                order.push(n);
            }
        }
    }
    let mut seen = Vec::new();
    order.retain(|n| {
        let fresh = !seen.contains(n);
        seen.push(*n);
        fresh
    });
    if order != original_order {
        let data: Vec<u8> = order.iter().flat_map(|n| n.to_le_bytes()).collect();
        efi.write("BootOrder", GLOBAL_GUID, Some(&data))?;
        changed = true;
    }
    Ok(EntryState::Ok { changed })
}

/// The firmware entries of ours that exist now, for `status`: (number,
/// description, file) in `BootOrder` order first.
pub fn ours(efi: &Efi, esp: &Partition, is_ours: impl Fn(&str) -> bool) -> Result<Vec<(u16, String, String)>> {
    let order = boot_order(efi)?;
    let mut found: Vec<(u16, String, String)> = entries(efi)?
        .into_iter()
        .filter(|(_, o)| o.partuuid.is_some() && o.partuuid == esp.partuuid)
        .filter_map(|(n, o)| {
            let file = o.file?;
            is_ours(&file).then_some((n, o.description, file))
        })
        .collect();
    found.sort_by_key(|(n, _, _)| (order.iter().position(|o| o == n).unwrap_or(usize::MAX), *n));
    Ok(found)
}

/// The file a load option names, as a path below the ESP (`/` separated).
pub fn esp_relative(file: &str) -> String {
    file.trim_start_matches('\\').replace('\\', "/")
}

/// Whether a path below the ESP exists there, matching case-insensitively
/// as FAT does.
pub fn exists_on(esp: &Path, relative: &str) -> bool {
    esp.join(relative).exists()
}
