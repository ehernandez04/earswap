//! Developer tool: prints Apple "proximity pairing" BLE advertisements (what iPhones use to
//! show AirPods battery). Passive scan, read-only.  cargo run --example ble_scan -- [seconds]
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use windows::Devices::Bluetooth::Advertisement::*;
use windows::Foundation::TypedEventHandler;
use windows::Storage::Streams::DataReader;

fn main() -> windows_core::Result<()> {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let low_latency = std::env::args().any(|a| a == "--low-latency");
    let last: Arc<Mutex<HashMap<u64, Vec<u8>>>> = Arc::default();
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let watcher = BluetoothLEAdvertisementWatcher::new()?;
    watcher.SetScanningMode(BluetoothLEScanningMode::Passive)?;
    if low_latency {
        watcher.SetScanParameters(&BluetoothLEAdvertisementScanParameters::LowLatency()?)?;
    }
    let l = last.clone();
    let c = count.clone();
    let start = std::time::Instant::now();
    watcher.Received(&TypedEventHandler::new(
        move |_, args: windows_core::Ref<BluetoothLEAdvertisementReceivedEventArgs>| {
            let a = args.ok()?;
            let rssi = a.RawSignalStrengthInDBm()?;
            let addr = a.BluetoothAddress()?;
            for m in a.Advertisement()?.ManufacturerData()? {
                if m.CompanyId()? != 0x004C {
                    continue;
                }
                let buf = m.Data()?;
                let mut v = vec![0u8; buf.Length()? as usize];
                DataReader::FromBuffer(&buf)?.ReadBytes(&mut v)?;
                if v.first() != Some(&0x07) || v.get(1) != Some(&0x19) {
                    continue;
                }
                c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let mut map = l.lock().unwrap();
                if map.get(&addr) == Some(&v) {
                    continue;
                }
                map.insert(addr, v.clone());
                let hex: Vec<String> = v.iter().take(11).map(|b| format!("{b:02X}")).collect();
                let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
                println!(
                    "{:02}:{:02}:{:02} ({:5.1}s) addr={addr:012X} rssi={rssi:4} {}",
                    t.wHour, t.wMinute, t.wSecond, start.elapsed().as_secs_f32(), hex.join(" ")
                );
            }
            Ok(())
        },
    ))?;
    watcher.Start()?;
    std::thread::sleep(std::time::Duration::from_secs(secs));
    watcher.Stop()?;
    println!("{} AirPods-type messages in {secs} s", count.load(std::sync::atomic::Ordering::Relaxed));
    Ok(())
}
