use crate::media_hud::{labels, types::*};
use windows::{
    core::{implement, IUnknown, Interface, GUID, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::PROPERTYKEY,
        Media::Audio::{Endpoints::*, *},
        System::Com::{StructuredStorage::*, *},
    },
};
type Result<T> = windows::core::Result<T>;
use super::media_sessions::signal;
#[implement(IMMNotificationClient)]
struct Notice(u32);
impl IMMNotificationClient_Impl for Notice_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        signal(self.0, 2);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        signal(self.0, 2);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        signal(self.0, 2);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        signal(self.0, 2);
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        signal(self.0, 2);
        Ok(())
    }
}
#[implement(IAudioEndpointVolumeCallback)]
struct Level(u32);
impl IAudioEndpointVolumeCallback_Impl for Level_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        signal(self.0, 3);
        Ok(())
    }
}
pub struct Devices {
    devices: IMMDeviceEnumerator,
    notice: IMMNotificationClient,
    level: IAudioEndpointVolumeCallback,
    endpoint: Option<IAudioEndpointVolume>,
}
fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}
impl Devices {
    pub fn new(id: u32) -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let notice = Notice(id).into();
            devices.RegisterEndpointNotificationCallback(&notice)?;
            let mut d = Self {
                devices,
                notice,
                level: Level(id).into(),
                endpoint: None,
            };
            d.bind();
            Ok(d)
        }
    }
    pub fn bind(&mut self) {
        unsafe {
            if let Some(old) = self.endpoint.take() {
                let _ = old.UnregisterControlChangeNotify(&self.level);
            }
            let activated = self
                .devices
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .and_then(|d| d.Activate(CLSCTX_ALL, None));
            self.endpoint = match activated {
                Ok(ep) => Some(ep),
                Err(_) => {
                    // Re-acquire IMMDeviceEnumerator if the audio service restarted or invalidated handles.
                    if let Ok(fresh) =
                        CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    {
                        let _ = self
                            .devices
                            .UnregisterEndpointNotificationCallback(&self.notice);
                        let _ = fresh.RegisterEndpointNotificationCallback(&self.notice);
                        self.devices = fresh;
                        self.devices
                            .GetDefaultAudioEndpoint(eRender, eMultimedia)
                            .and_then(|d| d.Activate(CLSCTX_ALL, None))
                            .ok()
                    } else {
                        None
                    }
                }
            };
            if let Some(e) = &self.endpoint {
                let _ = e.RegisterControlChangeNotify(&self.level);
            }
        }
    }
    fn apply_volume(
        e: &IAudioEndpointVolume,
        change: Option<i32>,
        absolute: Option<u8>,
    ) -> Result<Volume> {
        let ctx = GUID::zeroed();
        unsafe {
            if let Some(level) = absolute {
                e.SetMasterVolumeLevelScalar(
                    (f32::from(level.min(100)) / 100.).clamp(0., 1.),
                    &ctx,
                )?;
            } else if let Some(delta) = change {
                if delta == 0 {
                    e.SetMute(!e.GetMute()?.as_bool(), &ctx)?;
                } else {
                    e.SetMasterVolumeLevelScalar(
                        (e.GetMasterVolumeLevelScalar()? + delta as f32 / 100.).clamp(0., 1.),
                        &ctx,
                    )?;
                }
            }
            Ok(Volume {
                level: (e.GetMasterVolumeLevelScalar()? * 100.).round() as u32,
                muted: e.GetMute()?.as_bool(),
            })
        }
    }
    fn volume_op(
        &mut self,
        change: Option<i32>,
        absolute: Option<u8>,
    ) -> std::result::Result<Volume, String> {
        if self.endpoint.is_none() {
            self.bind();
        }
        if let Some(e) = &self.endpoint {
            if let Ok(v) = Self::apply_volume(e, change, absolute) {
                return Ok(v);
            }
        }
        // Retry once after re-acquiring the active default render endpoint (recovers from
        // E_HANDLE 0x80070006 / AUDCLNT_E_DEVICE_INVALIDATED across device or driver resets).
        self.bind();
        let e = self.endpoint.as_ref().ok_or("No default audio output")?;
        Self::apply_volume(e, change, absolute).map_err(|err| err.to_string())
    }
    fn default_id(&self, role: ERole) -> Result<String> {
        unsafe {
            self.devices
                .GetDefaultAudioEndpoint(eRender, role)?
                .GetId()
                .map(take)
        }
    }
    fn list(&self) -> Result<Vec<Output>> {
        unsafe {
            let active = self.default_id(eMultimedia).unwrap_or_default();
            let list = self
                .devices
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut rows = vec![];
            for i in 0..list.GetCount()? {
                let Ok(device) = list.Item(i) else { continue };
                let Ok(id) = device.GetId().map(take) else {
                    continue;
                };
                let name = device
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
                    .and_then(|mut v| {
                        let name = PropVariantToStringAlloc(&v).map(take);
                        let _ = PropVariantClear(&mut v);
                        name
                    })
                    .unwrap_or_else(|_| "Audio device".into());
                rows.push(Output {
                    active: id == active,
                    id,
                    icon: labels::icon(&name),
                    name,
                });
            }
            Ok(rows)
        }
    }
}
impl Drop for Devices {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .devices
                .UnregisterEndpointNotificationCallback(&self.notice);
            if let Some(e) = &self.endpoint {
                let _ = e.UnregisterControlChangeNotify(&self.level);
            }
        }
    }
}
impl Audio for Devices {
    fn outputs(&self) -> std::result::Result<Vec<Output>, String> {
        self.list().map_err(|e| e.to_string())
    }
    fn volume(&mut self, change: Option<i32>) -> std::result::Result<Volume, String> {
        self.volume_op(change, None)
    }
    fn set_volume(&mut self, level: u8) -> std::result::Result<Volume, String> {
        self.volume_op(None, Some(level))
    }
    fn switch(&self, id: &str, all: bool) -> std::result::Result<(), String> {
        if !self.outputs()?.iter().any(|r| r.id == id) {
            return Err("Output disconnected".into());
        }
        let roles = if all {
            &[eConsole, eMultimedia, eCommunications][..]
        } else {
            &[eMultimedia][..]
        };
        let old = roles
            .iter()
            .map(|&r| self.default_id(r).unwrap_or_default())
            .collect::<Vec<_>>();
        let policy = Policy::new().map_err(|e| format!("Audio policy unavailable: {e}"))?;
        crate::media_hud::controller::switch_roles(&old, id, |i, name| {
            policy
                .set(name, roles[i])
                .map_err(|e| format!("Could not switch output: {e}"))
        })
    }
}
// The Vista interface omits ResetDeviceFormat.
struct Policy(IUnknown, usize);
impl Policy {
    fn new() -> Result<Self> {
        unsafe {
            let cls = GUID::from_u128(0x870af99c171d4f9eaf0de63df40c2bc9);
            let mut p = std::ptr::null_mut();
            let create = |iid: u128, p: &mut *mut std::ffi::c_void| {
                windows_sys::Win32::System::Com::CoCreateInstance(
                    (&cls as *const GUID).cast(),
                    std::ptr::null_mut(),
                    1,
                    (&GUID::from_u128(iid) as *const GUID).cast(),
                    p,
                )
            };
            let slot = if HRESULT(create(0xf8679f50850a41cf9c72430f290290c8, &mut p)).is_ok() {
                13
            } else {
                HRESULT(create(0x568b910844bf40b4900686afe5b5a620, &mut p)).ok()?;
                12
            };
            if p.is_null() {
                return Err(windows::core::Error::from_hresult(HRESULT(-2147467262)));
            }
            Ok(Self(IUnknown::from_raw(p), slot))
        }
    }
    fn set(&self, id: &str, role: ERole) -> Result<()> {
        unsafe {
            let raw = self.0.as_raw();
            let table = *(raw as *const *const *const ());
            let call: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT =
                std::mem::transmute(*table.add(self.1));
            let wide = windows::core::HSTRING::from(id);
            call(raw, PCWSTR(wide.as_ptr()), role).ok()
        }
    }
}
