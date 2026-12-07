//! Two kinds of error callers tell apart without reading the text: a refusal
//! (nothing was changed; the message gives the facts and the way forward) and
//! "the firmware variables cannot be written here". Every other error is an
//! ordinary failure.

use std::fmt;

#[derive(Debug)]
struct Refused(String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

#[derive(Debug)]
struct Unavailable(String);

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unavailable {}

/// A refusal: nothing was changed.
pub fn refused(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Refused(message.into()))
}

/// The firmware variables cannot be written here (no UEFI, efivarfs missing
/// or read-only, or the firmware refused the write).
pub fn unavailable(message: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Unavailable(message.into()))
}

/// `err` (or a cause in its chain) is a refusal.
pub fn is_refused(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| cause.downcast_ref::<Refused>().is_some())
}

/// `err` (or a cause in its chain) says the variables cannot be written.
pub fn is_unavailable(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| cause.downcast_ref::<Unavailable>().is_some())
}
