//! recboot owns everything on the EFI system partition (ESP) that is not a
//! boot entry: systemd-boot's file in `EFI/<ID>/` and its `.previous`, the
//! firmware's fallback path `EFI/BOOT/BOOT<ARCH>.EFI` (only when it is absent
//! or ours), the firmware boot entries (`Boot####`, `BootOrder`), systemd-boot's
//! own `Loader*` variables, the ESP checks and the loader refresh after a
//! proven boot. Entries stay with their writers: recab writes the A/B entries,
//! recupdate the mutable ones. Both link this library.
//!
//! It is a base tool of both OSes, so every update brings the newest copy to
//! every installed system, in both install modes.

pub mod error;
pub mod esp;
pub mod firmware;
pub mod loader;
pub mod os;
pub mod pe;
pub mod vars;

pub use error::{is_refused, is_unavailable, refused, unavailable};

/// The flag that skips the ESP's partition type check (install level only),
/// for firmware that boots a plain FAT partition.
pub const ESP_TYPE_ANY_FLAG: &str = "--esp-type-any";
/// The flag that moves a foreign `EFI/BOOT/BOOT<ARCH>.EFI` aside
/// (`.<ID>-saved`) and puts this OS's loader there.
pub const TAKE_FALLBACK_FLAG: &str = "--take-fallback";

/// What a firmware's boot menu key usually is, for the texts that send a
/// person there.
pub const FIRMWARE_MENU_KEYS: &str = "usually F12, F8 or Esc";
