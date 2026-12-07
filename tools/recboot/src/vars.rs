//! EFI variables through efivarfs: 4 bytes of attributes, then the data.
//! systemd-boot's own `Loader*` variables (a NUL-terminated UTF-16LE entry
//! id under its vendor GUID) and the firmware's global ones (`Boot####`,
//! `BootOrder`) are read and written here and nowhere else. No `bootctl`,
//! no `efibootmgr`.
//!
//! A directory of plain files stands in for efivarfs in a scratch tree.

use anyhow::{anyhow, Context, Result};
use std::ffi::CString;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::error::unavailable;

/// systemd-boot's vendor GUID.
pub const LOADER_GUID: &str = "4a67b082-0a4c-41cf-b6c7-440b29bb8c4f";
/// The UEFI global variable GUID (`Boot####`, `BootOrder`, `SecureBoot`).
pub const GLOBAL_GUID: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
/// Non-volatile, boot-service and runtime access.
pub const ATTRIBUTES: u32 = 0x7;
const FS_IMMUTABLE_FL: libc::c_int = 0x10;
const EFIVARFS_MAGIC: i64 = 0xde5e81e4;

/// systemd-boot's variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoaderVar {
    /// The entry booted by default (over loader.conf's `default`).
    Default,
    /// The entry booted once, at the next boot; systemd-boot removes it then.
    OneShot,
    /// The entry systemd-boot started this boot (it writes it; read only).
    Selected,
}

impl LoaderVar {
    pub fn name(self) -> &'static str {
        match self {
            LoaderVar::Default => "LoaderEntryDefault",
            LoaderVar::OneShot => "LoaderEntryOneShot",
            LoaderVar::Selected => "LoaderEntrySelected",
        }
    }
}

/// A machine's firmware variables; `None` paths for a system installed
/// under a root, whose firmware is not this machine's.
#[derive(Debug, Clone)]
pub struct Efi {
    firmware: Option<(PathBuf, PathBuf)>,
}

impl Efi {
    /// This machine's: `/sys/firmware/efi` and its `efivars`.
    pub fn system() -> Self {
        Self::at(PathBuf::from("/sys/firmware/efi"), PathBuf::from("/sys/firmware/efi/efivars"))
    }

    /// The variables at `efivars`, for a machine booted through UEFI when
    /// `efi_dir` exists.
    pub fn at(efi_dir: PathBuf, efivars: PathBuf) -> Self {
        Self {
            firmware: Some((efi_dir, efivars)),
        }
    }

    /// No firmware: reads find nothing, writes are unavailable.
    pub fn none() -> Self {
        Self { firmware: None }
    }

    fn path(&self, name: &str, guid: &str) -> Option<PathBuf> {
        self.firmware.as_ref().map(|(_, vars)| vars.join(format!("{name}-{guid}")))
    }

    /// The names (without the GUID) of the variables with `guid`.
    pub fn names(&self, guid: &str) -> Result<Vec<String>> {
        let Some((_, vars)) = &self.firmware else {
            return Ok(Vec::new());
        };
        let suffix = format!("-{guid}");
        let mut names = Vec::new();
        let entries = match fs::read_dir(vars) {
            Ok(entries) => entries,
            Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(err) => return Err(anyhow!(err).context(format!("listing '{}'", vars.display()))),
        };
        for entry in entries {
            let name = entry?.file_name().to_string_lossy().into_owned();
            if let Some(stem) = name.strip_suffix(&suffix) {
                names.push(stem.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    /// A variable's data (without the attributes); `None` when unset or
    /// there is no firmware.
    pub fn read(&self, name: &str, guid: &str) -> Result<Option<Vec<u8>>> {
        let Some(path) = self.path(name, guid) else {
            return Ok(None);
        };
        let Some(bytes) = target_root::read_optional_bytes(&path)
            .with_context(|| format!("reading the EFI variable '{}'", path.display()))?
        else {
            return Ok(None);
        };
        Ok(Some(bytes.get(4..).unwrap_or_default().to_vec()))
    }

    /// Why the variables cannot be written, or `Ok` when they can: a machine
    /// not started through UEFI, efivarfs missing or mounted read-only.
    pub fn can_write(&self) -> std::result::Result<(), String> {
        let Some((efi_dir, vars)) = &self.firmware else {
            return Err("the firmware of a system installed under a root is not this machine's".into());
        };
        if !efi_dir.is_dir() {
            return Err(format!(
                "'{}' is missing: this machine did not start through UEFI",
                efi_dir.display()
            ));
        }
        if !vars.is_dir() {
            return Err(format!("efivarfs is not mounted at '{}'", vars.display()));
        }
        match read_only(vars) {
            Ok(true) => Err(format!("efivarfs is mounted read-only at '{}'", vars.display())),
            Ok(false) => Ok(()),
            Err(err) => Err(format!("'{}' cannot be read: {err}", vars.display())),
        }
    }

    /// Write `data` with `attributes`, or remove the variable with `None`.
    /// Writes only when the value changes. A write the firmware or the
    /// kernel refuses (EROFS, EPERM, EACCES) is [`crate::is_unavailable`].
    pub fn write(&self, name: &str, guid: &str, data: Option<&[u8]>) -> Result<()> {
        self.can_write().map_err(unavailable)?;
        let path = self.path(name, guid).expect("can_write checked the firmware");
        if self.read(name, guid)?.as_deref() == data {
            return Ok(());
        }
        let context = || format!("writing the EFI variable '{}'", path.display());
        let (_, vars) = self.firmware.as_ref().expect("checked");
        let efivarfs = is_efivarfs(vars).with_context(context)?;
        let refused = |err: std::io::Error| -> anyhow::Error {
            match err.raw_os_error() {
                Some(libc::EROFS | libc::EPERM | libc::EACCES) => {
                    unavailable(format!("{}: {err}", context()))
                }
                _ => anyhow!(err).context(context()),
            }
        };
        if efivarfs && path.exists() {
            clear_immutable(&path).map_err(refused)?;
        }
        let Some(data) = data else {
            return match fs::remove_file(&path) {
                Err(err) if err.kind() != ErrorKind::NotFound => Err(refused(err)),
                _ => Ok(()),
            };
        };
        let mut bytes = ATTRIBUTES.to_le_bytes().to_vec();
        bytes.extend_from_slice(data);
        if !efivarfs {
            return fs::write(&path, &bytes).map_err(refused);
        }
        // efivarfs replaces a variable with each complete write; never truncated.
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(refused)?;
        let written = file.write(&bytes).map_err(refused)?;
        if written != bytes.len() {
            return Err(anyhow!("short write ({written} of {} bytes)", bytes.len())).with_context(context);
        }
        Ok(())
    }

    /// A systemd-boot variable's entry id; `None` when unset or empty.
    pub fn loader_get(&self, var: LoaderVar) -> Result<Option<String>> {
        let Some(data) = self.read(var.name(), LOADER_GUID)? else {
            return Ok(None);
        };
        let value = utf16(&data).with_context(|| format!("{} is not UTF-16", var.name()))?;
        Ok((!value.is_empty()).then_some(value))
    }

    /// Set a systemd-boot variable to `value`, or remove it.
    pub fn loader_set(&self, var: LoaderVar, value: Option<&str>) -> Result<()> {
        let data = value.map(utf16_bytes);
        self.write(var.name(), LOADER_GUID, data.as_deref())
    }

    /// The firmware's Secure Boot state: `Some(true)` when on, `None` when
    /// it cannot be read.
    pub fn secure_boot(&self) -> Option<bool> {
        self.read("SecureBoot", GLOBAL_GUID).ok().flatten().map(|d| d.first() == Some(&1))
    }
}

/// A NUL-terminated UTF-16LE string, up to its NUL.
pub fn utf16(data: &[u8]) -> Result<String> {
    let units: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16(&units).map_err(|_| anyhow!("not a UTF-16 string"))
}

/// `text` as NUL-terminated UTF-16LE.
pub fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn read_only(dir: &Path) -> std::io::Result<bool> {
    let c = CString::new(dir.as_os_str().as_bytes())?;
    // SAFETY: statvfs writes one struct this function owns.
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(st.f_flag & libc::ST_RDONLY != 0)
}

fn is_efivarfs(dir: &Path) -> std::io::Result<bool> {
    let c = CString::new(dir.as_os_str().as_bytes())?;
    // SAFETY: statfs writes one struct this function owns.
    let mut st: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut st) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(st.f_type as i64 == EFIVARFS_MAGIC)
}

/// efivarfs marks variables immutable: clear that before changing one.
fn clear_immutable(path: &Path) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let file = fs::File::open(path)?;
    let mut flags: libc::c_int = 0;
    // SAFETY: FS_IOC_GETFLAGS/SETFLAGS read and write one int on an open fd.
    unsafe {
        if libc::ioctl(file.as_raw_fd(), libc::FS_IOC_GETFLAGS, &mut flags) != 0 {
            return Err(std::io::Error::last_os_error());
        }
        if flags & FS_IMMUTABLE_FL != 0 {
            flags &= !FS_IMMUTABLE_FL;
            if libc::ioctl(file.as_raw_fd(), libc::FS_IOC_SETFLAGS, &flags) != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
    }
    Ok(())
}
