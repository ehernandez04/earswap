// EarSwap - swap your AirPods between an iPhone and a Windows PC with one key.
#![windows_subsystem = "windows"]

mod app;
mod audio;
mod autostart;
mod ble;
mod bt;
mod config;
mod i18n;
mod log;
mod media;
mod util;

fn main() {
    if let Err(e) = app::run() {
        log::write(&format!("FATAL: {e}"));
        std::process::exit(1);
    }
}
