//! Asks the Windows Bluetooth audio driver to connect or disconnect a paired device.
//!
//! Path: audio endpoint -> its device topology -> the connector's kernel-streaming filter ->
//! IKsControl, then KSPROPSETID_BtAudio one-shot reconnect/disconnect. This is the same
//! mechanism the "Connect" button in Windows' Bluetooth settings ends up using, and it works
//! while the device is disconnected.

use crate::audio::enumerator;
use crate::util::{pcwstr, take_pwstr, wide};
use windows::Win32::Media::Audio::IDeviceTopology;
use windows::Win32::Media::KernelStreaming::{IKsControl, KSIDENTIFIER, KSPROPERTY_TYPE_GET};
use windows::Win32::System::Com::CLSCTX_ALL;
use windows_core::{GUID, Result};

const KSPROPSETID_BT_AUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
const ONESHOT_RECONNECT: u32 = 0;
const ONESHOT_DISCONNECT: u32 = 1;

fn ks_control(endpoint_id: &str) -> Result<IKsControl> {
    unsafe {
        let en = enumerator()?;
        let w = wide(endpoint_id);
        let dev = en.GetDevice(pcwstr(&w))?;
        let topo: IDeviceTopology = dev.Activate(CLSCTX_ALL, None)?;
        let conn = topo.GetConnector(0)?;
        let filter_id = take_pwstr(conn.GetDeviceIdConnectedTo()?);
        let fw = wide(&filter_id);
        let filter = en.GetDevice(pcwstr(&fw))?;
        filter.Activate(CLSCTX_ALL, None)
    }
}

/// Checks that the driver control can be reached for this endpoint.
pub fn available(endpoint_id: &str) -> Result<()> {
    ks_control(endpoint_id).map(|_| ())
}

/// Sends a connect (`true`) or disconnect (`false`) request. Returns once the request is accepted;
/// the actual connection completes a few seconds later.
pub fn one_shot(endpoint_id: &str, connect: bool) -> Result<()> {
    let ks = ks_control(endpoint_id)?;
    let mut prop = KSIDENTIFIER::default();
    prop.Anonymous.Anonymous.Set = KSPROPSETID_BT_AUDIO;
    prop.Anonymous.Anonymous.Id = if connect { ONESHOT_RECONNECT } else { ONESHOT_DISCONNECT };
    prop.Anonymous.Anonymous.Flags = KSPROPERTY_TYPE_GET;
    let mut returned = 0u32;
    unsafe {
        ks.KsProperty(
            &prop,
            size_of::<KSIDENTIFIER>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
        )
    }
}
