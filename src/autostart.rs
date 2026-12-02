//! "Start with Windows": a value under HKCU\...\Run (per user, no admin needed).

use crate::util::{pcwstr, wide};
use windows::Win32::System::Registry::*;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "EarSwap";

fn command() -> String {
    let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
    format!("\"{exe}\"")
}

/// True when the Run entry exists and points to this exe.
pub fn enabled() -> bool {
    let (k, n) = (wide(RUN), wide(NAME));
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, pcwstr(&k), pcwstr(&n), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size))
    };
    if r.is_err() {
        return false;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&buf[..len]).eq_ignore_ascii_case(&command())
}

pub fn set(on: bool) -> windows_core::Result<()> {
    let (k, n) = (wide(RUN), wide(NAME));
    unsafe {
        if on {
            let v = wide(&command());
            RegSetKeyValueW(HKEY_CURRENT_USER, pcwstr(&k), pcwstr(&n), REG_SZ.0, Some(v.as_ptr() as _), (v.len() * 2) as u32).ok()
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, pcwstr(&k), pcwstr(&n));
            if r == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND { Ok(()) } else { r.ok() }
        }
    }
}
