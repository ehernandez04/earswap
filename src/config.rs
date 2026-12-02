//! Settings file: %APPDATA%\EarSwap\config.toml (created with defaults on first run).

use serde::Deserialize;
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub device: String,
    pub calls_device: String,
    pub hotkey: String,
    pub pause_on_disconnect: bool,
    pub resume_on_connect: bool,
    pub ear_detection: bool,
    pub low_battery: u8,
    pub notifications: bool,
    pub language: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            device: "AirPods".into(),
            calls_device: String::new(),
            hotkey: "Ctrl+Alt+A".into(),
            pause_on_disconnect: true,
            resume_on_connect: true,
            ear_detection: true,
            low_battery: 20,
            notifications: true,
            language: "auto".into(),
        }
    }
}

const TEMPLATE: &str = r#"# EarSwap settings. Changes are picked up the next time you open the tray menu.

# Part of your earbuds' name, as shown in Windows Settings > Sound.
device = "AirPods"

# Optional: another headset to use for calls (Teams, Zoom...) while the earbuds are on this PC,
# and for all sound when they leave. Part of its name, e.g. "Jabra". Empty = don't change it.
calls_device = ""

# Global shortcut that connects / releases the earbuds. Modifiers: Ctrl, Alt, Shift, Win.
hotkey = "Ctrl+Alt+A"

# Pause whatever is playing on the PC when the earbuds leave it.
pause_on_disconnect = true

# When they come back within 30 minutes, resume what was paused.
resume_on_connect = true

# AirPods only: pause when you take one out while they're on this PC, resume when it goes back in.
ear_detection = true

# AirPods only: warn when a bud's battery drops to this % (0 = never).
low_battery = 20

# Show a notification on every change.
notifications = true

# "auto", "en" or "es".
language = "auto"
"#;

pub fn path() -> PathBuf {
    crate::util::data_dir(false).join("config.toml")
}

pub fn modified() -> Option<SystemTime> {
    std::fs::metadata(path()).and_then(|m| m.modified()).ok()
}

/// Loads the settings, creating the file on first run. On a syntax error, logs it and uses defaults.
pub fn load() -> Config {
    let p = path();
    if !p.exists() {
        let _ = std::fs::write(&p, TEMPLATE);
    }
    match std::fs::read_to_string(&p).map(|s| toml::from_str::<Config>(&s)) {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => {
            crate::log::write(&format!("config.toml has an error, using defaults: {e}"));
            Config::default()
        }
        Err(e) => {
            crate::log::write(&format!("cannot read config.toml, using defaults: {e}"));
            Config::default()
        }
    }
}

/// Parses "Ctrl+Alt+A" into (MOD_* flags, virtual-key code).
pub fn parse_hotkey(s: &str) -> Option<(u32, u32)> {
    let (mut mods, mut vk) = (0u32, None);
    for part in s.split('+').map(|p| p.trim().to_ascii_uppercase()) {
        match part.as_str() {
            "CTRL" | "CONTROL" => mods |= 0x2,
            "ALT" => mods |= 0x1,
            "SHIFT" => mods |= 0x4,
            "WIN" | "WINDOWS" => mods |= 0x8,
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => vk = Some(k.as_bytes()[0] as u32),
            k if k.starts_with('F') => {
                let n: u32 = k[1..].parse().ok()?;
                if !(1..=24).contains(&n) {
                    return None;
                }
                vk = Some(0x70 + n - 1);
            }
            _ => return None,
        }
    }
    if mods == 0 { None } else { vk.map(|v| (mods, v)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys() {
        assert_eq!(parse_hotkey("Ctrl+Alt+A"), Some((0x3, 0x41)));
        assert_eq!(parse_hotkey("win + shift + f9"), Some((0xC, 0x78)));
        assert_eq!(parse_hotkey("A"), None);
        assert_eq!(parse_hotkey("Ctrl+Nope"), None);
    }

    #[test]
    fn template_parses() {
        let c: Config = toml::from_str(TEMPLATE).unwrap();
        assert_eq!(c.device, "AirPods");
        assert!(c.calls_device.is_empty());
    }
}
