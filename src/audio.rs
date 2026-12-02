#![allow(non_snake_case)] // COM method names follow the Windows SDK
//! Core Audio: find output devices, read their state and change the Windows default output.

use crate::util::{pcwstr, take_pwstr, wide};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToStringAlloc, PropVariantToUInt32,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STGM_READ};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows_core::{GUID, HRESULT, IUnknown, PCWSTR, Result, implement, interface};

pub fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

#[derive(Clone, Debug)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    /// EndpointFormFactor: 3 = headphones (stereo music), 5 = headset (hands-free/calls).
    pub form: i32,
    /// Underlying device instance id, e.g. BTHENUM\{...}_VID&0001004C_PID&2027\... for Bluetooth.
    pub instance: String,
}

/// PKEY_Device_InstanceId of the endpoint's device.
const PKEY_INSTANCE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb3f8fa53_0004_438e_9003_51a46e139bfc), pid: 2 };

/// All output devices that are connected or paired-but-disconnected (Bluetooth shows as "unplugged").
pub fn outputs() -> Result<Vec<Endpoint>> {
    let mask = DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0);
    let mut v = Vec::new();
    unsafe {
        let en = enumerator()?;
        let col = en.EnumAudioEndpoints(eRender, mask)?;
        for i in 0..col.GetCount()? {
            let dev = col.Item(i)?;
            let id = take_pwstr(dev.GetId()?);
            let store = dev.OpenPropertyStore(STGM_READ)?;
            let name = prop_string(&store, &PKEY_Device_FriendlyName);
            let form = prop_u32(&store, &PKEY_AudioEndpoint_FormFactor).map(|f| f as i32).unwrap_or(-1);
            let instance = prop_string(&store, &PKEY_INSTANCE);
            v.push(Endpoint { id, name, form, instance });
        }
    }
    Ok(v)
}

unsafe fn prop_string(store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore, key: &PROPERTYKEY) -> String {
    unsafe {
        let Ok(mut pv) = store.GetValue(key) else { return String::new() };
        let s = PropVariantToStringAlloc(&pv).map(|p| take_pwstr(p)).unwrap_or_default();
        let _ = PropVariantClear(&mut pv as *mut PROPVARIANT);
        s
    }
}

unsafe fn prop_u32(store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
    unsafe {
        let mut pv = store.GetValue(key).ok()?;
        let r = PropVariantToUInt32(&pv).ok();
        let _ = PropVariantClear(&mut pv as *mut PROPVARIANT);
        r
    }
}

/// DEVICE_STATE of an endpoint: 1 = active (connected), 8 = unplugged (Bluetooth disconnected); None = gone.
pub fn state(id: &str) -> Option<u32> {
    unsafe {
        let en = enumerator().ok()?;
        let w = wide(id);
        let dev = en.GetDevice(pcwstr(&w)).ok()?;
        dev.GetState().ok().map(|s| s.0)
    }
}

pub fn is_active(id: &str) -> bool {
    state(id) == Some(DEVICE_STATE_ACTIVE.0)
}

// IPolicyConfig is undocumented but is what the Windows Sound settings use to change the default device.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self) -> HRESULT;
    fn GetDeviceFormat(&self) -> HRESULT;
    fn ResetDeviceFormat(&self) -> HRESULT;
    fn SetDeviceFormat(&self) -> HRESULT;
    fn GetProcessingPeriod(&self) -> HRESULT;
    fn SetProcessingPeriod(&self) -> HRESULT;
    fn GetShareMode(&self) -> HRESULT;
    fn SetShareMode(&self) -> HRESULT;
    fn GetPropertyValue(&self) -> HRESULT;
    fn SetPropertyValue(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Makes `id` the default output for the given roles (eConsole, eMultimedia, eCommunications).
pub fn set_default(id: &str, roles: &[ERole]) -> Result<()> {
    unsafe {
        let pc: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)?;
        let w = wide(id);
        for r in roles {
            pc.SetDefaultEndpoint(pcwstr(&w), *r).ok()?;
        }
    }
    Ok(())
}

/// Posts `msg` to the window whenever a device appears, disappears or changes state.
#[implement(IMMNotificationClient)]
struct Notifier {
    hwnd: isize,
    msg: u32,
}

impl Notifier {
    fn poke(&self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as _)), self.msg, WPARAM(0), LPARAM(0));
        }
    }
}

impl IMMNotificationClient_Impl for Notifier_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> Result<()> {
        self.poke();
        Ok(())
    }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> Result<()> {
        self.poke();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> Result<()> {
        self.poke();
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _flow: EDataFlow, _role: ERole, _id: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

/// Keeps the registration alive; unregisters on drop.
pub struct Watch {
    en: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

pub fn watch(hwnd: HWND, msg: u32) -> Result<Watch> {
    unsafe {
        let en = enumerator()?;
        let client: IMMNotificationClient = Notifier { hwnd: hwnd.0 as isize, msg }.into();
        en.RegisterEndpointNotificationCallback(&client)?;
        Ok(Watch { en, client })
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = self.en.UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}
