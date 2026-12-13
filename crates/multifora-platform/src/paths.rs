//! Comparison keys are separate from physical paths. Do not follow symlinks or
//! require the destination to exist. Errors are propagated before file moves.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathKey(OsString);

/// Absolute lexical path, preserving the original spelling of file names.
pub fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return std::env::current_dir();
    }
    if path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path contains NUL",
        ));
    }
    let full = std::path::absolute(path)?;
    #[cfg(not(windows))]
    {
        use std::path::Component;
        let mut normalized = PathBuf::new();
        for part in full.components() {
            match part {
                Component::ParentDir => {
                    normalized.pop();
                }
                Component::CurDir => {}
                _ => normalized.push(part.as_os_str()),
            }
        }
        Ok(normalized)
    }
    #[cfg(windows)]
    {
        Ok(full)
    }
}

#[cfg(windows)]
fn encode(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().collect()
}

#[cfg(windows)]
fn prefix(value: &[u16], prefix: &str) -> bool {
    value
        .iter()
        .copied()
        .take(prefix.len())
        .eq(prefix.encode_utf16())
}

/// Normal Windows paths and their explicit long-path spellings denote the
/// same location unless the verbatim spelling changes component semantics.
#[cfg(windows)]
fn strip_safe_verbatim(value: Vec<u16>) -> Vec<u16> {
    let tail = if prefix(&value, r"\\?\UNC\") || prefix(&value, r"\\?\unc\") {
        &value[8..]
    } else if prefix(&value, r"\\?\") && value.get(5) == Some(&58) && value.get(6) == Some(&92) {
        &value[4..]
    } else {
        return value;
    };
    if tail.split(|unit| *unit == 92).any(|component| {
        component
            .last()
            .is_some_and(|last| *last == 32 || *last == 46)
            || component.contains(&47)
    }) {
        return value;
    }
    if prefix(&value, r"\\?\UNC\") || prefix(&value, r"\\?\unc\") {
        [vec![92, 92], tail.to_vec()].concat()
    } else {
        tail.to_vec()
    }
}

/// Python ntpath.normcase uses invariant Windows lowercase before full fold.
#[cfg(windows)]
fn invariant_lower(value: &[u16]) -> io::Result<Vec<u16>> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LCMapStringEx(
            locale: *const u16,
            flags: u32,
            source: *const u16,
            length: i32,
            destination: *mut u16,
            capacity: i32,
            version: *const core::ffi::c_void,
            reserved: *mut core::ffi::c_void,
            sort_handle: isize,
        ) -> i32;
    }
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let length = i32::try_from(value.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path too long"))?;
    let locale = [0_u16];
    // SAFETY: invariant locale is NUL-terminated; source is live with explicit length.
    let capacity = unsafe {
        LCMapStringEx(
            locale.as_ptr(),
            0x100,
            value.as_ptr(),
            length,
            core::ptr::null_mut(),
            0,
            core::ptr::null(),
            core::ptr::null_mut(),
            0,
        )
    };
    if capacity == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut result = vec![0; capacity as usize];
    // SAFETY: destination is separately allocated with the requested capacity.
    let written = unsafe {
        LCMapStringEx(
            locale.as_ptr(),
            0x100,
            value.as_ptr(),
            length,
            result.as_mut_ptr(),
            capacity,
            core::ptr::null(),
            core::ptr::null_mut(),
            0,
        )
    };
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    result.truncate(written as usize);
    Ok(result)
}

#[cfg(windows)]
fn fold_wide(value: &[u16]) -> Vec<u16> {
    let mut result = Vec::with_capacity(value.len());
    let mut buffer = String::new();
    for decoded in char::decode_utf16(value.iter().copied()) {
        match decoded {
            Ok(ch) => {
                buffer.clear();
                multifora_core::unicode::push_casefold(ch, &mut buffer);
                result.extend(buffer.encode_utf16());
            }
            Err(error) => result.push(error.unpaired_surrogate()),
        }
    }
    result
}

/// A lexical, case-insensitive queue identity, not a file ID or a security
/// boundary. Hardlinks and junctions are deliberately not resolved.
pub fn normalized_path_key(path: &Path) -> io::Result<PathKey> {
    let full = absolute_path(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let value = strip_safe_verbatim(encode(&full));
        let separators: Vec<_> = value
            .into_iter()
            .map(|u| if u == 47 { 92 } else { u })
            .collect();
        let lower = invariant_lower(&separators)?;
        Ok(PathKey(OsString::from_wide(&fold_wide(&lower))))
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        // Preserve invalid UTF-8 bytes rather than merging unrelated names.
        let mut result = Vec::new();
        let mut bytes = full.as_os_str().as_bytes();
        while !bytes.is_empty() {
            match std::str::from_utf8(bytes) {
                Ok(valid) => {
                    result.extend(multifora_core::unicode::casefold(valid).as_bytes());
                    break;
                }
                Err(error) => {
                    let n = error.valid_up_to();
                    let valid = std::str::from_utf8(&bytes[..n]).expect("validated UTF-8 prefix");
                    result.extend(multifora_core::unicode::casefold(valid).as_bytes());
                    let invalid = error.error_len().unwrap_or(bytes.len() - n);
                    result.extend(&bytes[n..n + invalid]);
                    bytes = &bytes[n + invalid..];
                }
            }
        }
        Ok(PathKey(OsString::from_vec(result)))
    }
    #[cfg(not(any(windows, unix)))]
    {
        let value = full
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "path is not Unicode"))?;
        Ok(PathKey(multifora_core::unicode::casefold(value).into()))
    }
}

/// Win32 APIs that do not opt into longPathAware need explicit verbatim paths.
/// Use the absolute spelling, not a folded comparison key.
#[cfg(windows)]
pub(crate) fn wide_api_path(path: &Path) -> io::Result<Vec<u16>> {
    let full = absolute_path(path)?;
    let value = encode(&full);
    let mut result = if value.len() >= 248 && !prefix(&value, r"\\?\") && !prefix(&value, r"\\.\") {
        if prefix(&value, r"\\") {
            [
                r"\\?\UNC\".encode_utf16().collect::<Vec<_>>(),
                value[2..].to_vec(),
            ]
            .concat()
        } else {
            [r"\\?\".encode_utf16().collect::<Vec<_>>(), value].concat()
        }
    } else {
        value
    };
    result.push(0);
    Ok(result)
}
