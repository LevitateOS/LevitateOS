//! Reading one section of a PE image (an EFI program), and the version a
//! systemd-boot or a shim carries: `.sdmagic` holds
//! `#### LoaderInfo: systemd-boot <version> ####` (what `bootctl update`
//! compares), `.sbat` a `shim,<generation>,...` line.

use std::cmp::Ordering;

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// The raw data of section `name` (`.sdmagic`), or `None` when `bytes` is
/// not a PE image or has no such section.
pub fn section<'a>(bytes: &'a [u8], name: &str) -> Option<&'a [u8]> {
    if bytes.get(0..2)? != b"MZ" {
        return None;
    }
    let pe = u32_at(bytes, 0x3c)? as usize;
    if bytes.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let coff = pe + 4;
    let count = u16_at(bytes, coff + 2)? as usize;
    let optional = u16_at(bytes, coff + 16)? as usize;
    let table = coff + 20 + optional;
    for index in 0..count {
        let header = table + index * 40;
        let raw_name = bytes.get(header..header + 8)?;
        let end = raw_name.iter().position(|b| *b == 0).unwrap_or(8);
        if &raw_name[..end] != name.as_bytes() {
            continue;
        }
        let virtual_size = u32_at(bytes, header + 8)? as usize;
        let raw_size = u32_at(bytes, header + 16)? as usize;
        let offset = u32_at(bytes, header + 20)? as usize;
        let size = if virtual_size == 0 { raw_size } else { virtual_size.min(raw_size) };
        return bytes.get(offset..offset + size);
    }
    None
}

/// The image is a systemd-boot (a PE image with a `.sdmagic` section).
pub fn is_systemd_boot(bytes: &[u8]) -> bool {
    loader_version(bytes).is_some()
}

/// systemd-boot's version from `.sdmagic` (`262.1-1.fc45`).
pub fn loader_version(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(section(bytes, ".sdmagic")?).into_owned();
    let rest = text.split("LoaderInfo: systemd-boot ").nth(1)?;
    let version = rest.split(" ####").next()?.trim().trim_end_matches('\0');
    (!version.is_empty()).then(|| version.to_string())
}

/// Compare two versions the way systemd's `strverscmp_improved` does, close
/// enough for loader versions: runs of digits compare as numbers, runs of
/// letters as text, `~` sorts before anything (a pre-release), other
/// separators only split.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.as_bytes(), b.as_bytes());
    loop {
        let skip = |s: &[u8]| -> usize { s.iter().take_while(|c| !c.is_ascii_alphanumeric() && **c != b'~').count() };
        a = &a[skip(a)..];
        b = &b[skip(b)..];
        match (a.first(), b.first()) {
            (None, None) => return Ordering::Equal,
            (Some(b'~'), Some(b'~')) => {
                a = &a[1..];
                b = &b[1..];
                continue;
            }
            (Some(b'~'), _) => return Ordering::Less,
            (_, Some(b'~')) => return Ordering::Greater,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            _ => {}
        }
        let digits_a = a[0].is_ascii_digit();
        let digits_b = b[0].is_ascii_digit();
        if digits_a != digits_b {
            // A number sorts after letters (1.0 > 1.a), as in systemd.
            return if digits_a { Ordering::Greater } else { Ordering::Less };
        }
        let run = |s: &[u8]| -> usize {
            s.iter().take_while(|c| if digits_a { c.is_ascii_digit() } else { c.is_ascii_alphabetic() }).count()
        };
        let (la, lb) = (run(a), run(b));
        let (ra, rb) = (&a[..la], &b[..lb]);
        let order = if digits_a {
            let ta = trim_zeros(ra);
            let tb = trim_zeros(rb);
            ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb))
        } else {
            ra.cmp(rb)
        };
        if order != Ordering::Equal {
            return order;
        }
        a = &a[la..];
        b = &b[lb..];
    }
}

fn trim_zeros(s: &[u8]) -> &[u8] {
    let zeros = s.iter().take_while(|c| **c == b'0').count();
    &s[zeros..]
}
