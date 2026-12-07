//! The ESP checks, at two levels.
//!
//! - Install level (`recab init` in both modes, `recsetup`'s plan): a separate
//!   mount point, vfat, and the partition type of an EFI system partition
//!   (GPT `c12a7328-f81f-11d2-ba4b-00a0c93ec93b` or MBR `0xef`).
//!   [`ESP_TYPE_ANY_FLAG`](crate::ESP_TYPE_ANY_FLAG) skips the type check.
//! - Running level (`recupdate apply`, `recboot refresh`): mount point and
//!   vfat only. A wrong type is a warning there, never a gate, so a system
//!   installed when the type was not checked keeps updating.
//!
//! The facts the firmware entry needs (partition number, start, size) are
//! read from sysfs at the same time.

use anyhow::{Context, Result};
use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::error::refused;

/// The GPT type of an EFI system partition, lower case (as blkid prints it).
pub const ESP_GPT_TYPE: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
/// The MBR type of an EFI system partition, as blkid prints it.
pub const ESP_MBR_TYPE: &str = "0xef";

/// Which check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Before a system is installed: mount point, vfat, partition type.
    Install,
    /// On a running system: mount point and vfat; a wrong type warns.
    Running,
}

/// The ESP as the checks found it.
#[derive(Debug, Clone)]
pub struct Partition {
    /// Where it is mounted (`/boot`, or `<target>/boot`).
    pub mount: PathBuf,
    /// The block device, canonical (`/dev/sda1`).
    pub device: PathBuf,
    /// Lower case; `None` on a disk without a GPT.
    pub partuuid: Option<String>,
    /// The partition table's type for it (a GPT GUID in lower case, or
    /// `0xef`); `None` when it could not be read.
    pub part_type: Option<String>,
    /// The partition number, start and size in the disk's logical blocks;
    /// `None` when the device is not a partition sysfs describes.
    pub number: Option<u32>,
    pub start_lba: Option<u64>,
    pub size_lba: Option<u64>,
}

impl Partition {
    /// The partition type is an ESP's.
    pub fn has_esp_type(&self) -> bool {
        self.part_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case(ESP_GPT_TYPE) || t.eq_ignore_ascii_case(ESP_MBR_TYPE))
    }
}

/// The result of a check: the partition, and warnings (running level).
#[derive(Debug, Clone)]
pub struct Checked {
    pub partition: Partition,
    pub warnings: Vec<String>,
}

/// Check the ESP mounted at `mount` at `level`. `type_any` skips the type
/// check at install level. A refusal ([`crate::is_refused`]) names what is
/// there and the way forward.
pub fn check(mount: &Path, level: Level, type_any: bool) -> Result<Checked> {
    let shown = mount.display().to_string();
    let path = fs::canonicalize(mount).map_err(|err| {
        refused(format!(
            "'{shown}' does not exist ({err}); mount the EFI system partition there"
        ))
    })?;
    let table = target_root::mount_table().context("reading the mount table")?;
    let mounted = table.iter().rev().find(|m| m.mount_point == path).ok_or_else(|| {
        refused(format!(
            "'{shown}' is not a mount point; mount the EFI system partition there"
        ))
    })?;
    let device = fs::canonicalize(&mounted.source).unwrap_or_else(|_| PathBuf::from(&mounted.source));
    let part_type = target_root::blkid_probe_tag(&device, "PART_ENTRY_TYPE")
        .ok()
        .flatten()
        .map(|t| t.to_ascii_lowercase());
    let (number, start_lba, size_lba) = sysfs_facts(&device);
    let partuuid = target_root::partuuid(&device).ok().flatten();
    let partition = Partition {
        mount: path.clone(),
        device: device.clone(),
        partuuid,
        part_type,
        number,
        start_lba,
        size_lba,
    };
    let type_words = partition.part_type.as_deref().unwrap_or("unknown").to_string();
    if mounted.fstype != "vfat" {
        return Err(refused(format!(
            "'{shown}' is {} on {} with partition type {type_words}, not an EFI system partition. \
Mount the ESP at {shown}, or set the type with `sfdisk --part-type <disk> <n> U`",
            mounted.fstype,
            device.display()
        )));
    }
    let mut warnings = Vec::new();
    if !partition.has_esp_type() {
        let text = format!(
            "'{shown}' is vfat on {} with partition type {type_words}, not an EFI system partition",
            device.display()
        );
        match level {
            Level::Install if !type_any => {
                return Err(refused(format!(
                    "{text}. Mount the ESP at {shown}, or set the type with `sfdisk --part-type <disk> <n> U`. \
For firmware that boots a plain FAT partition, {} skips this check",
                    crate::ESP_TYPE_ANY_FLAG
                )));
            }
            Level::Install => warnings.push(format!("{text}; {} was given", crate::ESP_TYPE_ANY_FLAG)),
            Level::Running => warnings.push(format!(
                "{text}; the system keeps working, but some firmware does not start from it"
            )),
        }
    }
    Ok(Checked { partition, warnings })
}

/// The partition number, start and size (in logical blocks) from sysfs.
fn sysfs_facts(device: &Path) -> (Option<u32>, Option<u64>, Option<u64>) {
    let Some(name) = device.file_name() else {
        return (None, None, None);
    };
    let entry = Path::new("/sys/class/block").join(name);
    let read = |file: &str| -> Option<u64> {
        fs::read_to_string(entry.join(file)).ok()?.trim().parse().ok()
    };
    let Some(number) = read("partition") else {
        return (None, None, None);
    };
    // sysfs counts in 512-byte units; the device path counts logical blocks.
    let block = fs::canonicalize(&entry)
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("queue/logical_block_size")))
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| t.trim().parse::<u64>().ok())
        .filter(|b| *b >= 512)
        .unwrap_or(512);
    let to_lba = |sectors: u64| sectors * 512 / block;
    (
        u32::try_from(number).ok(),
        read("start").map(to_lba),
        read("size").map(to_lba),
    )
}

/// Free bytes on the filesystem holding `path`.
pub fn free_bytes(path: &Path) -> Result<u64> {
    let c = CString::new(path.as_os_str().as_bytes())?;
    // SAFETY: statvfs writes one struct this function owns.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error()).with_context(|| format!("statvfs '{}'", path.display()));
    }
    Ok(st.f_bavail as u64 * st.f_frsize as u64)
}
