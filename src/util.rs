use std::path::PathBuf;
use windows::Win32::System::Com::CoTaskMemFree;
use windows_core::{PCWSTR, PWSTR};

/// Null-terminated UTF-16 copy of `s`.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Copies `s` into a fixed-size UTF-16 buffer, truncating and always null-terminating.
pub fn copy_wide(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for c in s.encode_utf16() {
        if n + 1 >= dst.len() {
            break;
        }
        dst[n] = c;
        n += 1;
    }
    dst[n] = 0;
}

/// Converts a COM-allocated string to `String` and frees it.
pub unsafe fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as _)) };
    s
}

pub fn pcwstr(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}

/// %APPDATA%\EarSwap (settings) and %LOCALAPPDATA%\EarSwap (log).
pub fn data_dir(local: bool) -> PathBuf {
    let var = if local { "LOCALAPPDATA" } else { "APPDATA" };
    let base = std::env::var_os(var).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let dir = base.join("EarSwap");
    let _ = std::fs::create_dir_all(&dir);
    dir
}
