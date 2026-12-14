//! Battery, charging and in-ear status from the Bluetooth LE advertisements AirPods broadcast
//! (Apple "proximity pairing" message, the one iPhones use for the battery pop-up).
//! Passive scan only: nothing is sent to the AirPods, no driver needed.
//!
//! Payload layout (manufacturer data, company 0x004C), as observed on AirPods Pro 3:
//!   [0] 0x07 type  [1] 0x19 length  [2] 0x01  [3..5] model id (LE, e.g. 0x2027)
//!   [5] status: 0x20 set = sent by the pod whose battery is in the low nibble of [6] (left);
//!       when clear the message is "flipped". 0x02 = that pod in ear, 0x08 = the other pod in ear.
//!   [6] pod batteries, one nibble each, 0-10 (x10 %), 15 = unknown
//!   [7] high nibble: charging flags (0x1 / 0x2 pods, 0x4 case); low nibble: case battery
//!   [8..] lid counter, colour and an encrypted part (unused)

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Devices::Bluetooth::Advertisement::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows_core::{Ref, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pods {
    /// Battery in %, rounded to 10; None = unknown (e.g. pod not reported).
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub charging_left: bool,
    pub charging_right: bool,
    pub charging_case: bool,
    pub in_ear_left: bool,
    pub in_ear_right: bool,
}

impl Pods {
    pub fn in_ear_count(&self) -> u8 {
        self.in_ear_left as u8 + self.in_ear_right as u8
    }
}

fn level(n: u8) -> Option<u8> {
    (n <= 10).then_some(n * 10)
}

/// Decodes a proximity-pairing payload if it comes from earbuds of the given model.
pub fn parse(model: u16, d: &[u8]) -> Option<Pods> {
    if d.len() < 9 || d[0] != 0x07 || d[1] != 0x19 || d[2] != 0x01 || u16::from_le_bytes([d[3], d[4]]) != model {
        return None;
    }
    let status = d[5];
    let flipped = status & 0x20 == 0;
    let (hi, lo) = (d[6] >> 4, d[6] & 0x0F);
    let (l, r) = if flipped { (hi, lo) } else { (lo, hi) };
    let flags = d[7] >> 4;
    let (this_in, other_in) = (status & 0x02 != 0, status & 0x08 != 0);
    let (this_chg, other_chg) = (flags & 0x1 != 0, flags & 0x2 != 0);
    Some(Pods {
        left: level(l),
        right: level(r),
        case: level(d[7] & 0x0F),
        charging_left: if flipped { other_chg } else { this_chg },
        charging_right: if flipped { this_chg } else { other_chg },
        charging_case: flags & 0x4 != 0,
        in_ear_left: if flipped { other_in } else { this_in },
        in_ear_right: if flipped { this_in } else { other_in },
    })
}

/// Reads "VID&0001004C_PID&2027" from a Bluetooth device instance id: Apple model id, if Apple.
pub fn apple_model(instance_id: &str) -> Option<u16> {
    let up = instance_id.to_ascii_uppercase();
    let i = up.find("VID&0001004C_PID&")? + "VID&0001004C_PID&".len();
    u16::from_str_radix(up.get(i..i + 4)?, 16).ok()
}

/// Ignore weaker signals: someone else's AirPods across the room.
const MIN_RSSI: i16 = -80;
/// A source we haven't heard from in this long no longer counts.
const SOURCE_TTL: Duration = Duration::from_secs(20);

/// Last reported level of one part (left, right, case): (percent, charging, when).
pub type Known = Option<(u8, bool, Instant)>;

/// Another source must be this much stronger (dB, averaged) to replace the one we follow.
const SWITCH_MARGIN: f32 = 10.0;

struct Source {
    /// Averaged signal strength: single readings jump by 10 dB or more.
    rssi: f32,
    pods: Pods,
    seen: Instant,
}

/// What the followed source last said. `source` is its (random, rotating) address: statuses with
/// different sources may come from different pairs, so never compare one with the other.
#[derive(Clone, Copy)]
pub struct Status {
    pub source: u64,
    pub pods: Pods,
    pub seen: Instant,
}

#[derive(Default)]
struct Shared {
    sources: HashMap<u64, Source>,
    current: Option<Status>,
    /// AirPods only report a bud's battery while it's out of the case (and the case's while
    /// its lid is open), so remember the last value of each.
    known: [Known; 3],
}

impl Shared {
    /// Records an advertisement. Returns whether the followed source or its status changed.
    ///
    /// Someone nearby may have the same AirPods model, and nothing in the message says whose
    /// they are. So follow one source, the strongest, and stay with it while it is heard.
    fn receive(&mut self, addr: u64, rssi: i16, pods: Pods, now: Instant) -> bool {
        self.sources.retain(|_, s| now.duration_since(s.seen) < SOURCE_TTL);
        let rssi = rssi as f32;
        let s = self.sources.entry(addr).or_insert(Source { rssi, pods, seen: now });
        s.rssi += (rssi - s.rssi) * 0.2;
        s.pods = pods;
        s.seen = now;

        let Some((&best, strongest)) = self
            .sources
            .iter()
            .filter(|(_, s)| s.rssi >= MIN_RSSI as f32)
            .max_by(|a, b| a.1.rssi.total_cmp(&b.1.rssi))
        else {
            return false;
        };
        let followed = self.current.map(|c| c.source).filter(|a| {
            self.sources.get(a).is_some_and(|s| s.rssi >= MIN_RSSI as f32 && strongest.rssi < s.rssi + SWITCH_MARGIN)
        });
        let source = followed.unwrap_or(best);
        let s = &self.sources[&source];
        let (p, seen) = (s.pods, s.seen);
        let changed = self.current.map(|c| (c.source, c.pods)) != Some((source, p));
        self.current = Some(Status { source, pods: p, seen });
        if source == addr {
            let parts = [(p.left, p.charging_left), (p.right, p.charging_right), (p.case, p.charging_case)];
            for (slot, (level, charging)) in self.known.iter_mut().zip(parts) {
                if let Some(l) = level {
                    *slot = Some((l, charging, now));
                }
            }
        }
        changed
    }
}

pub struct Watch {
    watcher: BluetoothLEAdvertisementWatcher,
    shared: Arc<Mutex<Shared>>,
}

impl Watch {
    /// Latest status and when it was last confirmed by an advertisement.
    pub fn current(&self) -> Option<Status> {
        self.shared.lock().unwrap().current
    }

    /// Last known [left, right, case] levels, even if not reported right now.
    pub fn known(&self) -> [Known; 3] {
        self.shared.lock().unwrap().known
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.watcher.Stop();
    }
}

/// Starts listening; posts `msg` to the window whenever the decoded status changes.
pub fn watch(model: u16, hwnd: HWND, msg: u32) -> Result<Watch> {
    let shared: Arc<Mutex<Shared>> = Arc::default();
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
    let s = shared.clone();
    let hwnd = hwnd.0 as isize;
    watcher.Received(&TypedEventHandler::new(
        move |_, args: Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            let a = args.ok()?;
            for m in a.Advertisement()?.ManufacturerData()? {
                if m.CompanyId()? != 0x004C {
                    continue;
                }
                let buf = m.Data()?;
                let mut v = vec![0u8; buf.Length()? as usize];
                DataReader::FromBuffer(&buf)?.ReadBytes(&mut v)?;
                let Some(p) = parse(model, &v) else { continue };
                let changed = s.lock().unwrap().receive(a.BluetoothAddress()?, a.RawSignalStrengthInDBm()?, p, Instant::now());
                if changed {
                    unsafe {
                        let _ = PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(0), LPARAM(0));
                    }
                }
            }
            Ok(())
        },
    ))?;
    watcher.Start()?;
    Ok(Watch { watcher, shared })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    // Captured from AirPods Pro 3 (model 0x2027) while testing.
    #[test]
    fn both_in_ears() {
        let p = parse(0x2027, &hex("07 19 01 27 20 2B A6 8F 11 00 05")).unwrap();
        assert_eq!((p.left, p.right, p.case), (Some(60), Some(100), None));
        assert!(p.in_ear_left && p.in_ear_right);
        assert!(!p.charging_left && !p.charging_right && !p.charging_case);
    }

    #[test]
    fn one_pod_out() {
        let left_out = parse(0x2027, &hex("07 19 01 27 20 29 A6 8F 11 00 05")).unwrap();
        assert_eq!(left_out.in_ear_count(), 1);
        assert!(!left_out.in_ear_left && left_out.in_ear_right);
        let right_out = parse(0x2027, &hex("07 19 01 27 20 23 A6 8F 11 00 05")).unwrap();
        assert!(right_out.in_ear_left && !right_out.in_ear_right);
    }

    #[test]
    fn only_left_in_use() {
        let p = parse(0x2027, &hex("07 19 01 27 20 22 F7 8F 11 00 05")).unwrap();
        assert_eq!((p.left, p.right), (Some(70), None));
        assert_eq!(p.in_ear_count(), 1);
    }

    #[test]
    fn in_case_both_senders_agree() {
        let a = parse(0x2027, &hex("07 19 01 27 20 35 A6 B7 52 00 05")).unwrap();
        let b = parse(0x2027, &hex("07 19 01 27 20 55 6A B7 51 00 05")).unwrap();
        assert_eq!(a, b);
        assert_eq!((a.left, a.right, a.case), (Some(60), Some(100), Some(70)));
        assert!(a.charging_left && a.charging_right && !a.charging_case);
        assert_eq!(a.in_ear_count(), 0);
    }

    #[test]
    fn rejects_other_models_and_devices() {
        assert!(parse(0x2027, &hex("07 19 01 19 20 22 FA 8F 10 00 05")).is_none()); // other AirPods model
        assert!(parse(0x2027, &hex("07 11 06 D8 34 93 17 E1 C4 B4 27")).is_none()); // not a pods message
    }

    fn pods(left: u8, right: Option<u8>) -> Pods {
        Pods { left: Some(left), right, in_ear_left: true, in_ear_right: right.is_some(), ..Default::default() }
    }

    // Two people with the same model side by side: their statuses must not be mixed.
    #[test]
    fn follows_one_pair_when_two_are_near() {
        let (mut sh, t) = (Shared::default(), Instant::now());
        let (ours, other) = (pods(70, None), pods(80, Some(80)));
        assert!(sh.receive(1, -40, ours, t));
        for i in 1..50 {
            let now = t + Duration::from_secs(i);
            // The other pair is sometimes the stronger one for a moment.
            assert!(!sh.receive(2, if i % 5 == 0 { -38 } else { -48 }, other, now));
            assert!(!sh.receive(1, if i % 5 == 0 { -50 } else { -38 }, ours, now));
        }
        let c = sh.current.unwrap();
        assert_eq!((c.source, c.pods), (1, ours));
        assert_eq!(sh.known[1], None); // the other pair's right bud isn't shown as ours
    }

    #[test]
    fn reports_changes_of_the_followed_pair() {
        let (mut sh, t) = (Shared::default(), Instant::now());
        sh.receive(1, -40, pods(70, Some(70)), t);
        assert!(sh.receive(1, -40, pods(70, None), t + Duration::from_secs(1)));
        assert_eq!(sh.current.unwrap().pods.in_ear_count(), 1);
    }

    #[test]
    fn moves_on_when_the_source_goes_quiet_or_another_is_clearly_closer() {
        let (mut sh, t) = (Shared::default(), Instant::now());
        sh.receive(1, -40, pods(70, None), t);
        sh.receive(2, -45, pods(80, None), t + SOURCE_TTL); // e.g. the address rotated
        assert_eq!(sh.current.unwrap().source, 2);
        sh.receive(3, -30, pods(90, None), t + SOURCE_TTL);
        assert_eq!(sh.current.unwrap().source, 3);
    }

    #[test]
    fn model_from_instance_id() {
        let id = r"{1}.BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&0001004C_PID&2027\8&1A2B3C4&0&001122334455_C00000000";
        assert_eq!(apple_model(id), Some(0x2027));
        assert_eq!(apple_model(r"BTHENUM\{0000110b}_VID&000105D6_PID&0001\x"), None);
    }
}
