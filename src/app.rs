//! Tray icon, global shortcut and the switching logic.

use crate::audio::{self, Endpoint};
use crate::config::{self, Config};
use crate::i18n::{self, Text};
use crate::util::{copy_wide, pcwstr, wide};
use crate::ble::{self, Pods};
use crate::{autostart, bt, log, media};
use std::cell::RefCell;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::{ERole, Headset, eCommunications, eConsole, eMultimedia};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::{LIM_LARGE, LIM_SMALL, LoadIconMetric};
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::{PCWSTR, Result, w};

const WM_APP_TRAY: u32 = WM_APP + 1;
// Tray callback events with NOTIFYICON_VERSION_4 (NIN_SELECT = WM_USER, NIN_KEYSELECT = WM_USER + 1).
const TRAY_SELECT: u32 = WM_USER;
const TRAY_KEYSELECT: u32 = WM_USER + 1;
const WM_APP_DEVICE: u32 = WM_APP + 2;
const WM_APP_PAUSED: u32 = WM_APP + 3;
const WM_APP_PODS: u32 = WM_APP + 4;
const TIMER_EAR: usize = 4;
const TIMER_STALE: usize = 5;
/// A change in how many buds are in your ears must hold this long before pausing/resuming.
const EAR_SETTLE: Duration = Duration::from_millis(300);
/// Battery info older than this is no longer shown.
const PODS_STALE: Duration = Duration::from_secs(120);
const HOTKEY_ID: i32 = 1;
const TIMER_CONNECT: usize = 1;
const TIMER_BLINK: usize = 2;
const TIMER_RETRY: usize = 3;
/// If the first request hasn't connected after this, send it once more (a Bluetooth page can be missed).
const RETRY_AFTER: Duration = Duration::from_secs(14);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(25);
const ICON_ON: u16 = 1;
const ICON_OFF: u16 = 2;

const CMD_TOGGLE: usize = 1;
const CMD_AUTOSTART: usize = 2;
const CMD_SETTINGS: usize = 3;
const CMD_LOG: usize = 4;
const CMD_EXIT: usize = 9;

#[derive(Clone)]
struct Earbuds {
    music: Endpoint,
    hands_free: Option<Endpoint>,
}

struct App {
    hwnd: HWND,
    cfg: Config,
    cfg_time: Option<SystemTime>,
    text: &'static Text,
    hotkey: Option<String>,
    ear: Option<Earbuds>,
    connected: bool,
    connecting_until: Option<Instant>,
    connect_started: Option<Instant>,
    blink: bool,
    released_by_user: bool,
    pending_dest: String,
    icon_on: HICON,
    icon_off: HICON,
    icon_large: HICON,
    taskbar_created: u32,
    _watch: Option<audio::Watch>,
    ble: Option<ble::Watch>,
    ble_model: Option<u16>,
    pods: Option<Pods>,
    /// Who sent `pods`; see `ble::Status::source`.
    pods_source: Option<u64>,
    /// Buds in ears as last acted upon, and how many there were before ear detection paused.
    ear_count: u8,
    ear_paused_from: Option<u8>,
    low_battery_warned: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Runs `f` on the app state unless it is already borrowed (re-entrant message).
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn contains_ci(hay: &str, needle: &str) -> bool {
    !needle.is_empty() && hay.to_lowercase().contains(&needle.to_lowercase())
}

/// "Headphones (AirPods Pro - Find My)" -> "AirPods Pro - Find My".
fn short_name(name: &str) -> String {
    match (name.find('('), name.rfind(')')) {
        (Some(a), Some(b)) if b > a + 1 => name[a + 1..b].to_string(),
        _ => name.to_string(),
    }
}

/// Pauses (`resume == false`) or resumes media on a worker thread (WinRT calls block).
fn spawn_media(resume: bool) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let (verb, r) = if resume { ("resumed", media::resume_paused()) } else { ("paused", media::pause_all()) };
        match r {
            Ok(apps) => apps.iter().for_each(|a| log::write(&format!("  {verb}: {a}"))),
            Err(e) => log::write(&format!("  media control failed: {e}")),
        }
    });
}

fn is_hands_free(e: &Endpoint) -> bool {
    e.form == Headset.0 || e.name.contains("Hands-Free")
}

fn find_earbuds(pattern: &str) -> Option<Earbuds> {
    let all: Vec<Endpoint> = audio::outputs().ok()?.into_iter().filter(|e| contains_ci(&e.name, pattern)).collect();
    // Prefer the one currently connected when several pairings exist.
    let music = all.iter().filter(|e| !is_hands_free(e)).max_by_key(|e| audio::is_active(&e.id))?.clone();
    let hands_free = all.iter().filter(|e| is_hands_free(e)).max_by_key(|e| audio::is_active(&e.id)).cloned();
    Some(Earbuds { music, hands_free })
}

fn find_active(pattern: &str, exclude: &str) -> Option<Endpoint> {
    audio::outputs()
        .ok()?
        .into_iter()
        .find(|e| contains_ci(&e.name, pattern) && !contains_ci(&e.name, exclude) && audio::is_active(&e.id))
}

impl App {
    fn nid(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() }
    }

    fn tip(&self) -> String {
        let base = if self.connected {
            self.text.tip_on
        } else if self.connecting() {
            self.text.connecting_title
        } else {
            self.text.tip_off
        };
        let mut tip = base.to_string();
        if let Some(b) = self.battery_line() {
            tip.push('\n');
            tip.push_str(&b);
        }
        if let Some(h) = &self.hotkey {
            tip.push('\n');
            tip.push_str(h);
        }
        tip
    }

    /// "Izq. 60% · Der. 100% · Estuche 70% ⚡" (unknown parts left out).
    /// Values not reported for a while (bud in the case, lid closed) show their age.
    fn battery_line(&self) -> Option<String> {
        let known = self.ble.as_ref()?.known();
        let parts: Vec<String> = [self.text.left, self.text.right, self.text.case]
            .into_iter()
            .zip(known)
            .filter_map(|(label, k)| {
                let (v, charging, t) = k?;
                let mins = t.elapsed().as_secs() / 60;
                Some(if mins == 0 {
                    format!("{label} {v}%{}", if charging { " ⚡" } else { "" })
                } else {
                    format!("{label} {v}% ({})", self.text.ago.replace("{n}", &mins.to_string()))
                })
            })
            .collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// (Re)starts the Bluetooth LE listener when the earbuds are Apple ones.
    fn start_ble(&mut self) {
        let model = self.ear.as_ref().and_then(|e| ble::apple_model(&e.music.instance));
        if model == self.ble_model && (self.ble.is_some() || model.is_none()) {
            return;
        }
        self.ble = None;
        self.ble_model = model;
        self.pods = None;
        let Some(m) = model else { return };
        match ble::watch(m, self.hwnd, WM_APP_PODS) {
            Ok(w) => {
                log::write(&format!("listening for battery / in-ear status (model 0x{m:04X})"));
                self.ble = Some(w);
            }
            Err(e) => log::write(&format!("bluetooth LE listener unavailable: {e}")),
        }
    }

    /// New battery / in-ear status from the LE listener.
    fn on_pods(&mut self) {
        let Some(ble::Status { source, pods: p, .. }) = self.ble.as_ref().and_then(|b| b.current()) else { return };
        if self.pods != Some(p) {
            log::write(&format!(
                "pods: L {:?}{} R {:?}{} case {:?}{} in-ear L {} R {}",
                p.left,
                if p.charging_left { "+" } else { "" },
                p.right,
                if p.charging_right { "+" } else { "" },
                p.case,
                if p.charging_case { "+" } else { "" },
                p.in_ear_left,
                p.in_ear_right
            ));
        }
        self.pods = Some(p);
        self.tray_update();
        self.check_battery(&p);
        if self.pods_source != Some(source) {
            // Another address: maybe someone else's pair, so a different count isn't a bud going in or out.
            self.pods_source = Some(source);
            self.ear_count = p.in_ear_count();
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_EAR);
            }
            return;
        }
        if p.in_ear_count() != self.ear_count {
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_EAR, EAR_SETTLE.as_millis() as u32, None);
            }
        }
    }

    fn check_battery(&mut self, p: &Pods) {
        let threshold = self.cfg.low_battery;
        // Buds not charging (i.e. out of the case) with a known level.
        let levels: Vec<u8> = [(p.left, p.charging_left), (p.right, p.charging_right)]
            .into_iter()
            .filter_map(|(v, c)| if c { None } else { v })
            .collect();
        let Some(&lowest) = levels.iter().min() else { return };
        if threshold > 0 && lowest <= threshold && !self.low_battery_warned {
            self.low_battery_warned = true;
            let body = self.text.low_battery_body.replace("{levels}", &self.battery_line().unwrap_or_default());
            self.notify(self.text.low_battery_title, &body);
        } else if lowest > threshold.saturating_add(10) || p.charging_left || p.charging_right {
            self.low_battery_warned = false;
        }
    }

    /// The number of buds in your ears changed and held: pause or resume like an iPhone does.
    fn on_ear_settled(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER_EAR);
        }
        let Some(p) = self.pods else { return };
        let (before, now) = (self.ear_count, p.in_ear_count());
        if before == now {
            return;
        }
        self.ear_count = now;
        if !self.cfg.ear_detection || !self.connected {
            return;
        }
        if now < before && self.ear_paused_from.is_none() {
            log::write(&format!("bud taken out ({before} -> {now}): pausing"));
            self.ear_paused_from = Some(before);
            spawn_media(false);
        } else if let Some(from) = self.ear_paused_from
            && now >= from
        {
            log::write(&format!("bud back in ({before} -> {now}): resuming"));
            self.ear_paused_from = None;
            spawn_media(true);
        }
    }

    fn drop_stale_pods(&mut self) {
        let stale = self.ble.as_ref().and_then(|b| b.current()).is_none_or(|s| s.seen.elapsed() > PODS_STALE);
        if stale && self.pods.is_some() {
            self.pods = None;
            self.tray_update();
        }
    }

    fn connecting(&self) -> bool {
        self.connecting_until.is_some_and(|t| Instant::now() < t)
    }

    /// White = on this PC, grey = away; blinks between both while connecting.
    fn icon(&self) -> HICON {
        if self.connected || (self.connecting() && self.blink) { self.icon_on } else { self.icon_off }
    }

    fn tray_add(&self) {
        let mut n = self.nid();
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        n.uCallbackMessage = WM_APP_TRAY;
        n.hIcon = self.icon();
        copy_wide(&mut n.szTip, &self.tip());
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &n);
            n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &n);
        }
    }

    fn tray_update(&self) {
        let mut n = self.nid();
        n.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
        n.hIcon = self.icon();
        copy_wide(&mut n.szTip, &self.tip());
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
        }
    }

    fn notify(&self, title: &str, body: &str) {
        log::write(&format!("[notice] {title} - {body}"));
        if !self.cfg.notifications {
            return;
        }
        let mut n = self.nid();
        n.uFlags = NIF_INFO;
        copy_wide(&mut n.szInfoTitle, title);
        copy_wide(&mut n.szInfo, body);
        n.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | NIIF_RESPECT_QUIET_TIME;
        n.hBalloonIcon = self.icon_large;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
        }
    }

    fn register_hotkey(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ID);
        }
        self.hotkey = None;
        let Some((mods, vk)) = config::parse_hotkey(&self.cfg.hotkey) else {
            log::write(&format!("invalid hotkey \"{}\"", self.cfg.hotkey));
            return;
        };
        // 0x4000 = MOD_NOREPEAT: holding the keys doesn't fire it repeatedly.
        if unsafe { RegisterHotKey(Some(self.hwnd), HOTKEY_ID, HOT_KEY_MODIFIERS(mods | 0x4000), vk) }.is_ok() {
            log::write(&format!("hotkey {} registered", self.cfg.hotkey));
            self.hotkey = Some(self.cfg.hotkey.clone());
        } else {
            self.notify(self.text.error_title, &self.text.hotkey_taken.replace("{hotkey}", &self.cfg.hotkey));
        }
    }

    fn reload_config_if_changed(&mut self) {
        let t = config::modified();
        if t == self.cfg_time {
            return;
        }
        log::write("settings changed, reloading");
        self.cfg_time = t;
        self.cfg = config::load();
        self.text = i18n::pick(&self.cfg.language);
        self.ear = None;
        self.register_hotkey();
        self.refresh();
        self.tray_update();
    }

    fn set_default(&self, e: &Endpoint, roles: &[ERole]) {
        if let Err(e2) = audio::set_default(&e.id, roles) {
            log::write(&format!("  set default {} failed: {e2}", e.name));
        }
    }

    /// Re-reads the earbuds' state and reacts when it changed.
    fn refresh(&mut self) {
        if let Some(ear) = &self.ear
            && audio::state(&ear.music.id).is_none()
        {
            self.ear = None; // unpaired or re-paired: look again
        }
        if self.ear.is_none() {
            self.ear = find_earbuds(&self.cfg.device);
            if let Some(e) = &self.ear {
                log::write(&format!("earbuds: {} / hands-free: {}", e.music.name, e.hands_free.as_ref().map_or("-", |h| &h.name)));
            }
            self.start_ble();
        }
        let now = self.ear.as_ref().is_some_and(|e| audio::is_active(&e.music.id));
        if now == self.connected {
            return;
        }
        self.connected = now;
        self.ear_paused_from = None; // connect/disconnect handle pausing from here
        if now && let Some(t) = self.connect_started {
            log::write(&format!("connected in {:.1} s", t.elapsed().as_secs_f32()));
        }
        self.stop_connecting();
        if now { self.on_connected() } else { self.on_disconnected() }
        self.tray_update();
    }

    fn on_connected(&mut self) {
        log::write("earbuds CONNECTED to this PC");
        self.released_by_user = false;
        let Some(ear) = self.ear.clone() else { return };
        self.set_default(&ear.music, &[eConsole, eMultimedia]);
        let body = match find_active(&self.cfg.calls_device, &self.cfg.device) {
            Some(c) => {
                self.set_default(&c, &[eCommunications]);
                self.text.connected_body_calls.replace("{calls}", &short_name(&c.name))
            }
            None => self.text.connected_body.to_string(),
        };
        self.notify(self.text.connected_title, &body);
        if self.cfg.resume_on_connect {
            // Give Windows a moment to route audio to the AirPods before playback restarts.
            std::thread::spawn(|| unsafe {
                std::thread::sleep(Duration::from_millis(800));
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                match media::resume_paused() {
                    Ok(apps) => apps.iter().for_each(|a| log::write(&format!("  resumed: {a}"))),
                    Err(e) => log::write(&format!("  resume failed: {e}")),
                }
            });
        }
    }

    fn on_disconnected(&mut self) {
        log::write("earbuds DISCONNECTED from this PC");
        self.pending_dest = match find_active(&self.cfg.calls_device, &self.cfg.device) {
            Some(c) => {
                self.set_default(&c, &[eConsole, eMultimedia, eCommunications]);
                short_name(&c.name)
            }
            None => self.text.default_output.to_string(),
        };
        if self.cfg.pause_on_disconnect {
            let hwnd = self.hwnd.0 as isize;
            std::thread::spawn(move || {
                let n = unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    match media::pause_all() {
                        Ok(apps) => {
                            for a in &apps {
                                log::write(&format!("  paused: {a}"));
                            }
                            apps.len()
                        }
                        Err(e) => {
                            log::write(&format!("  pause failed: {e}"));
                            0
                        }
                    }
                };
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as _)), WM_APP_PAUSED, WPARAM(n), LPARAM(0));
                }
            });
        } else {
            self.after_disconnect(0);
        }
    }

    fn after_disconnect(&mut self, paused: usize) {
        let mut body = String::new();
        if paused > 0 {
            body.push_str(self.text.disconnected_paused);
            body.push(' ');
        }
        body.push_str(&self.text.disconnected_body.replace("{dest}", &self.pending_dest));
        let title = if self.released_by_user {
            body.push(' ');
            body.push_str(self.text.released_body);
            self.text.released_title
        } else {
            self.text.disconnected_title
        };
        self.released_by_user = false;
        self.notify(title, &body);
    }

    /// Shortcut / icon click: bring the earbuds here, or release them so the iPhone can take them.
    fn toggle(&mut self) {
        if self.ear.is_none() {
            self.ear = find_earbuds(&self.cfg.device);
        }
        let Some(ear) = self.ear.clone() else {
            self.notify(self.text.error_title, &self.text.not_found.replace("{device}", &self.cfg.device));
            return;
        };
        if audio::is_active(&ear.music.id) {
            self.released_by_user = true;
            for e in std::iter::once(&ear.music).chain(ear.hands_free.iter()) {
                match bt::one_shot(&e.id, false) {
                    Ok(()) => log::write(&format!("release requested: {}", e.name)),
                    Err(err) => log::write(&format!("release failed: {}: {err}", e.name)),
                }
            }
            return;
        }
        if self.connecting() {
            log::write("already connecting, ignoring");
            return;
        }
        match bt::one_shot(&ear.music.id, true) {
            Ok(()) => {
                log::write("connect requested");
                let now = Instant::now();
                self.connecting_until = Some(now + CONNECT_TIMEOUT);
                self.connect_started = Some(now);
                unsafe {
                    SetTimer(Some(self.hwnd), TIMER_CONNECT, CONNECT_TIMEOUT.as_millis() as u32, None);
                    SetTimer(Some(self.hwnd), TIMER_RETRY, RETRY_AFTER.as_millis() as u32, None);
                    SetTimer(Some(self.hwnd), TIMER_BLINK, 450, None);
                }
                self.tray_update();
                self.notify(self.text.connecting_title, self.text.connecting_body);
            }
            Err(e) => self.notify(self.text.error_title, &self.text.no_bt_control.replace("{err}", &format!("0x{:08X}", e.code().0))),
        }
    }

    fn stop_connecting(&mut self) {
        unsafe {
            for t in [TIMER_CONNECT, TIMER_RETRY, TIMER_BLINK] {
                let _ = KillTimer(Some(self.hwnd), t);
            }
        }
        self.connecting_until = None;
        self.connect_started = None;
        self.blink = false;
    }

    fn on_timer(&mut self, id: usize) {
        match id {
            TIMER_BLINK => {
                self.blink = !self.blink;
                self.tray_update();
            }
            TIMER_RETRY => {
                unsafe {
                    let _ = KillTimer(Some(self.hwnd), TIMER_RETRY);
                }
                if !self.connected && let Some(ear) = &self.ear {
                    let r = bt::one_shot(&ear.music.id, true);
                    log::write(&format!("still not connected, connect requested again: {r:?}"));
                }
            }
            TIMER_CONNECT => {
                self.stop_connecting();
                self.tray_update();
                if !self.connected {
                    self.notify(self.text.error_title, self.text.timeout_body);
                }
            }
            TIMER_EAR => self.on_ear_settled(),
            TIMER_STALE => {
                self.drop_stale_pods();
                self.tray_update(); // refresh the "N min ago" in the tooltip
            }
            _ => {}
        }
    }
}

fn open_in_notepad(path: &std::path::Path) {
    let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
}

fn show_menu(hwnd: HWND) {
    let Some((connected, hotkey, text, battery)) = with_app(|a| {
        a.reload_config_if_changed();
        (a.connected, a.hotkey.clone(), a.text, a.battery_line())
    }) else {
        return;
    };
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let wb = wide(&battery.unwrap_or_default());
        if wb.len() > 1 {
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, pcwstr(&wb));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        let mut label = if connected { text.menu_release } else { text.menu_connect }.to_string();
        if let Some(h) = hotkey {
            label = format!("{label}\t{h}");
        }
        let items: [(usize, String, bool); 4] = [
            (CMD_TOGGLE, label, false),
            (CMD_AUTOSTART, text.menu_autostart.into(), autostart::enabled()),
            (CMD_SETTINGS, text.menu_settings.into(), false),
            (CMD_LOG, text.menu_log.into(), false),
        ];
        let mut keep = Vec::new();
        for (i, (id, s, checked)) in items.into_iter().enumerate() {
            let w = wide(&s);
            let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(menu, flags, id, pcwstr(&w));
            keep.push(w);
            if i == 0 || i == 1 {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            }
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let we = wide(text.menu_exit);
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, pcwstr(&we));
        let _ = SetMenuDefaultItem(menu, CMD_TOGGLE as u32, 0);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        run_command(hwnd, cmd.0 as usize);
    }
}

fn run_command(hwnd: HWND, cmd: usize) {
    match cmd {
        CMD_TOGGLE => {
            with_app(|a| a.toggle());
        }
        CMD_AUTOSTART => {
            let on = !autostart::enabled();
            match autostart::set(on) {
                Ok(()) => log::write(&format!("start with Windows: {on}")),
                Err(e) => log::write(&format!("start with Windows failed: {e}")),
            }
        }
        CMD_SETTINGS => open_in_notepad(&config::path()),
        CMD_LOG => open_in_notepad(&log::path()),
        CMD_EXIT => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        _ => {}
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_APP_TRAY => {
            match (lp.0 & 0xFFFF) as u32 {
                TRAY_SELECT | TRAY_KEYSELECT => {
                    with_app(|a| a.toggle());
                }
                WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            with_app(|a| a.toggle());
            LRESULT(0)
        }
        WM_APP_DEVICE => {
            if with_app(|a| a.refresh()).is_none() {
                // Busy (e.g. menu open): try again shortly.
                unsafe {
                    let _ = PostMessageW(Some(hwnd), WM_APP_DEVICE, WPARAM(0), LPARAM(0));
                }
            }
            LRESULT(0)
        }
        WM_APP_PAUSED => {
            with_app(|a| a.after_disconnect(wp.0));
            LRESULT(0)
        }
        WM_APP_PODS => {
            with_app(|a| a.on_pods());
            LRESULT(0)
        }
        WM_TIMER => {
            with_app(|a| a.on_timer(wp.0));
            LRESULT(0)
        }
        WM_DESTROY => {
            with_app(|a| unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &a.nid());
                let _ = UnregisterHotKey(Some(a.hwnd), HOTKEY_ID);
            });
            APP.with(|a| a.borrow_mut().take());
            log::write("stopped");
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            // Explorer restarted: put the icon back.
            if with_app(|a| msg == a.taskbar_created && msg != 0).unwrap_or(false) {
                with_app(|a| a.tray_add());
                return LRESULT(0);
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("Local\\EarSwap"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;

        let first_run = !config::path().exists();
        let cfg = config::load();
        let text = i18n::pick(&cfg.language);
        log::write(&format!("started v{}", env!("CARGO_PKG_VERSION")));

        let hinst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = w!("EarSwapWindow");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hinst, lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(Default::default(), class, w!("EarSwap"), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(hinst), None)?;

        let icon = |id: u16, size| LoadIconMetric(Some(hinst), PCWSTR(id as usize as *const u16), size).unwrap_or_default();
        let mut app = App {
            hwnd,
            cfg_time: config::modified(),
            cfg,
            text,
            hotkey: None,
            ear: None,
            connected: false,
            connecting_until: None,
            connect_started: None,
            blink: false,
            released_by_user: false,
            pending_dest: String::new(),
            icon_on: icon(ICON_ON, LIM_SMALL),
            icon_off: icon(ICON_OFF, LIM_SMALL),
            icon_large: icon(ICON_ON, LIM_LARGE),
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            _watch: None,
            ble: None,
            ble_model: None,
            pods: None,
            pods_source: None,
            ear_count: 0,
            ear_paused_from: None,
            low_battery_warned: false,
        };
        // List every output once: makes "it doesn't find my device" easy to diagnose from the log.
        for e in audio::outputs().unwrap_or_default() {
            log::write(&format!("output: {} [form {}, state {}]", e.name, e.form, audio::state(&e.id).unwrap_or(0)));
        }
        app.ear = find_earbuds(&app.cfg.device);
        app.connected = app.ear.as_ref().is_some_and(|e| audio::is_active(&e.music.id));
        match &app.ear {
            Some(e) => {
                log::write(&format!("earbuds: {} / hands-free: {} / on this PC: {}", e.music.name, e.hands_free.as_ref().map_or("-", |h| &h.name), app.connected));
                if let Err(err) = bt::available(&e.music.id) {
                    log::write(&format!("bluetooth control unavailable: {err}"));
                }
            }
            None => log::write(&format!("no output device matches \"{}\"", app.cfg.device)),
        }
        app.tray_add();
        app.register_hotkey();
        app.start_ble();
        SetTimer(Some(hwnd), TIMER_STALE, 30_000, None);
        match audio::watch(hwnd, WM_APP_DEVICE) {
            Ok(w) => app._watch = Some(w),
            Err(e) => log::write(&format!("cannot watch audio devices: {e}")),
        }
        if app.ear.is_none() {
            app.notify(app.text.error_title, &app.text.not_found.replace("{device}", &app.cfg.device));
        } else if first_run {
            let hk = app.hotkey.clone().unwrap_or_default();
            app.notify("EarSwap", &app.text.started.replace("{hotkey}", &hk));
        }
        APP.with(|a| *a.borrow_mut() = Some(app));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
