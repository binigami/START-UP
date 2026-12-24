use crate::media_hud::{labels, types::*};
use std::sync::Mutex;
use windows::{
    core::{implement, IUnknown, Interface, GUID, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{E_FAIL, E_HANDLE, E_NOINTERFACE, E_NOTIMPL, PROPERTYKEY},
        Media::Audio::{Endpoints::*, *},
        System::Com::{StructuredStorage::*, *},
    },
};
type Result<T> = windows::core::Result<T>;
use super::media_sessions::signal;

const DEFAULT_ROLE_ORDER: [ERole; 2] = [eMultimedia, eConsole];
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
    selected_id: Mutex<Option<String>>,
}
fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}
enum VolumeTarget {
    Level(f32),
    Muted(bool),
}
impl VolumeTarget {
    fn write(&self, endpoint: &IAudioEndpointVolume) -> Result<()> {
        match *self {
            Self::Level(value) => Devices::set_scalar(endpoint, value),
            Self::Muted(value) => Devices::set_muted(endpoint, value),
        }
    }
}

/// Resolves an audio endpoint by explicit device ID first (when selected), then by
/// Windows default role order (`eMultimedia` -> `eConsole`).
fn resolve_with_fallback<T, E>(
    explicit_id: Option<&str>,
    mut by_id: impl FnMut(&str) -> std::result::Result<T, E>,
    mut by_role: impl FnMut(ERole) -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    if let Some(id) = explicit_id.filter(|s| !s.trim().is_empty()) {
        if let Ok(ep) = by_id(id) {
            return Ok(ep);
        }
    }
    let mut last_err = None;
    for role in DEFAULT_ROLE_ORDER {
        match by_role(role) {
            Ok(ep) => return Ok(ep),
            Err(err) => last_err = Some(err),
        }
    }
    Err(last_err.expect("DEFAULT_ROLE_ORDER is non-empty"))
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
                selected_id: Mutex::new(None),
            };
            d.bind();
            Ok(d)
        }
    }

    fn activate_on_enumerator(
        devices: &IMMDeviceEnumerator,
        explicit_id: Option<&str>,
    ) -> Result<IAudioEndpointVolume> {
        unsafe {
            resolve_with_fallback(
                explicit_id,
                |id| {
                    let wide = windows::core::HSTRING::from(id);
                    devices
                        .GetDevice(PCWSTR(wide.as_ptr()))?
                        .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                },
                |role| {
                    devices
                        .GetDefaultAudioEndpoint(eRender, role)?
                        .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
                },
            )
        }
    }

    fn activate_endpoint(&self) -> Result<IAudioEndpointVolume> {
        let explicit = self
            .selected_id
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        Self::activate_on_enumerator(&self.devices, explicit.as_deref())
    }

    pub fn bind(&mut self) {
        unsafe {
            if let Some(old) = self.endpoint.take() {
                let _ = old.UnregisterControlChangeNotify(&self.level);
            }
            // Keep selected_id aligned with the current default eMultimedia endpoint when Windows changes it.
            if let Ok(current_default) = self.default_id(eMultimedia) {
                *self.selected_id.lock().unwrap_or_else(|e| e.into_inner()) = Some(current_default);
            }
            let activated = self.activate_endpoint();
            self.endpoint = match activated {
                Ok(ep) => Some(ep),
                Err(_) => {
                    // Re-acquire IMMDeviceEnumerator if the audio service restarted or invalidated handles.
                    if let Ok(fresh) = CoCreateInstance::<_, IMMDeviceEnumerator>(
                        &MMDeviceEnumerator,
                        None,
                        CLSCTX_ALL,
                    ) {
                        let _ = self
                            .devices
                            .UnregisterEndpointNotificationCallback(&self.notice);
                        let _ = fresh.RegisterEndpointNotificationCallback(&self.notice);
                        self.devices = fresh;
                        let explicit = self
                            .selected_id
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        Self::activate_on_enumerator(&self.devices, explicit.as_deref()).ok()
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

    fn read_volume(e: &IAudioEndpointVolume) -> Result<Volume> {
        unsafe {
            Ok(Volume {
                level: (e.GetMasterVolumeLevelScalar()? * 100.).round() as u32,
                muted: e.GetMute()?.as_bool(),
            })
        }
    }

    fn unsupported(err: &windows::core::Error) -> bool {
        matches!(err.code(), E_HANDLE | E_NOTIMPL)
    }

    // Stop on reaching or crossing the target. Never fake success with blind SendInput
    // when Core Audio endpoint stepping fails or stalls.
    fn step_to(
        mut level: f32,
        target: f32,
        mut step: impl FnMut(bool) -> Result<f32>,
    ) -> Result<()> {
        let up = target > level;
        for _ in 0..128 {
            if (target - level).abs() < 0.005 || (target > level) != up {
                return Ok(());
            }
            let next = step(up)?;
            if next == level {
                return Err(windows::core::Error::from_hresult(E_FAIL));
            }
            if (next > level) != up {
                return Ok(());
            }
            level = next;
        }
        if (target - level).abs() < 0.02 || (target > level) != up {
            Ok(())
        } else {
            Err(windows::core::Error::from_hresult(E_FAIL))
        }
    }

    fn set_scalar(e: &IAudioEndpointVolume, scalar: f32) -> Result<()> {
        let ctx = GUID::zeroed();
        unsafe {
            match e.SetMasterVolumeLevelScalar(scalar, &ctx) {
                Err(err) if Self::unsupported(&err) => {}
                result => return result,
            }
            // Endpoint steps preserve stereo balance on drivers without scalar writes.
            Self::step_to(e.GetMasterVolumeLevelScalar()?, scalar, |up| {
                if up {
                    e.VolumeStepUp(&ctx)?;
                } else {
                    e.VolumeStepDown(&ctx)?;
                }
                e.GetMasterVolumeLevelScalar()
            })
        }
    }

    fn set_muted(e: &IAudioEndpointVolume, muted: bool) -> Result<()> {
        unsafe { e.SetMute(muted, &GUID::zeroed()) }
    }

    fn volume_op(&mut self, change: Option<i32>, absolute: Option<u8>) -> Result<Volume> {
        if change.is_none() && absolute.is_none() {
            if let Some(e) = &self.endpoint {
                if let Ok(value) = Self::read_volume(e) {
                    return Ok(value);
                }
            }
            self.bind();
            let ep = self.activate_endpoint()?;
            return Self::read_volume(&ep);
        }

        // Resolve the requested state once so retrying after a device reset
        // cannot apply a relative change twice.
        let mut endpoint = self.activate_endpoint()?;
        let apply = match (absolute, change) {
            (Some(level), _) => VolumeTarget::Level(f32::from(level.min(100)) / 100.),
            (_, Some(0)) => VolumeTarget::Muted(unsafe { !endpoint.GetMute()?.as_bool() }),
            (_, Some(delta)) => VolumeTarget::Level(
                (unsafe { endpoint.GetMasterVolumeLevelScalar()? } + delta as f32 / 100.)
                    .clamp(0., 1.),
            ),
            _ => unreachable!(),
        };
        if let Err(err) = apply.write(&endpoint) {
            if err.code() != AUDCLNT_E_DEVICE_INVALIDATED {
                return Err(err);
            }
            self.bind();
            endpoint = self.activate_endpoint()?;
            apply.write(&endpoint)?;
        }
        Self::read_volume(&endpoint).or_else(|_| Self::read_volume(&self.activate_endpoint()?))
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
            let active = self
                .default_id(eMultimedia)
                .or_else(|_| self.default_id(eConsole))
                .unwrap_or_default();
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
                // Prefer the driver's form factor even with localized or renamed devices.
                let form = device.OpenPropertyStore(STGM_READ)
                    .and_then(|store|store.GetValue(&PKEY_AudioEndpoint_FormFactor))
                    .and_then(|mut v|{
                        let result=PropVariantToUInt32(&v);
                        let _=PropVariantClear(&mut v);
                        result
                    }).ok();
                let icon=match form{
                    Some(v) if v==Headphones.0 as u32=>"headphones",
                    Some(v) if v==Headset.0 as u32=>"headset",
                    _=>labels::icon(&name)
                };
                rows.push(Output {
                    active: id == active,
                    id,
                    icon,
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
        self.volume_op(change, None).map_err(|e| e.to_string())
    }
    fn set_volume(&mut self, level: u8) -> std::result::Result<Volume, String> {
        self.volume_op(None, Some(level)).map_err(|e| e.to_string())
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
        })?;
        *self.selected_id.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.to_string());
        Ok(())
    }
}
// The Vista interface omits ResetDeviceFormat.
struct Policy(IUnknown, usize);
impl Policy {
    fn new() -> Result<Self> {
        const CLSID_POLICY_CONFIG: u128 = 0x870af99c171d4f9eaf0de63df40c2bc9;
        const IID_POLICY_CONFIG: u128 = 0xf8679f50850a41cf9c72430f290290c8;
        const IID_POLICY_CONFIG_VISTA: u128 = 0x568b910844bf40b4900686afe5b5a620;
        unsafe {
            let cls = GUID::from_u128(CLSID_POLICY_CONFIG);
            let unknown: IUnknown = CoCreateInstance(&cls, None, CLSCTX_ALL)?;
            let mut ptr = std::ptr::null_mut();
            let iid_modern = GUID::from_u128(IID_POLICY_CONFIG);
            let slot = if unknown.query(&iid_modern, &mut ptr).is_ok() && !ptr.is_null() {
                13
            } else {
                ptr = std::ptr::null_mut();
                let iid_vista = GUID::from_u128(IID_POLICY_CONFIG_VISTA);
                unknown.query(&iid_vista, &mut ptr).ok()?;
                12
            };
            if ptr.is_null() {
                return Err(windows::core::Error::from_hresult(E_NOINTERFACE));
            }
            let table = *(ptr as *const *const *const ());
            if table.is_null() {
                let _ = IUnknown::from_raw(ptr);
                return Err(windows::core::Error::from_hresult(E_NOINTERFACE));
            }
            Ok(Self(IUnknown::from_raw(ptr), slot))
        }
    }
    fn set(&self, id: &str, role: ERole) -> Result<()> {
        unsafe {
            let raw = self.0.as_raw();
            if raw.is_null() {
                return Err(windows::core::Error::from_hresult(E_NOINTERFACE));
            }
            let table = *(raw as *const *const *const ());
            if table.is_null() {
                return Err(windows::core::Error::from_hresult(E_NOINTERFACE));
            }
            let fn_ptr = *table.add(self.1);
            if fn_ptr.is_null() {
                return Err(windows::core::Error::from_hresult(E_NOINTERFACE));
            }
            let call: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT =
                std::mem::transmute(fn_ptr);
            let wide = windows::core::HSTRING::from(id);
            call(raw, PCWSTR(wide.as_ptr()), role).ok()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::Error;

    #[test]
    fn endpoint_steps_stop_on_crossing() {
        let mut levels = [0.48, 0.46].into_iter();
        Devices::step_to(0.50, 0.47, |up| {
            assert!(!up);
            Ok(levels.next().unwrap())
        })
        .unwrap();
        assert!(levels.next().is_none());
    }

    #[test]
    fn stalled_or_unsupported_steps_return_explicit_error() {
        for code in [E_HANDLE, E_NOTIMPL] {
            let err = Devices::step_to(0.4, 0.8, |_| Err(Error::from_hresult(code))).unwrap_err();
            assert_eq!(err.code(), code);
        }
        // Stalled driver that reports no volume movement must return Err, not Ok.
        let stalled = Devices::step_to(0.4, 0.8, |_| Ok(0.4)).unwrap_err();
        assert_eq!(stalled.code(), E_FAIL);
    }

    #[test]
    fn invalidated_device_returns_invalidated_error() {
        let error = Devices::step_to(0.4, 0.8, |_| {
            Err(Error::from_hresult(AUDCLNT_E_DEVICE_INVALIDATED))
        })
        .unwrap_err();
        assert_eq!(error.code(), AUDCLNT_E_DEVICE_INVALIDATED);
    }

    #[test]
    fn role_selection_prefers_explicit_id_then_multimedia_then_console() {
        let mut tried_roles = Vec::new();
        let chosen = resolve_with_fallback(
            Some("usb-dac-1"),
            |id| {
                assert_eq!(id, "usb-dac-1");
                Ok::<&str, &str>("explicit-usb-dac")
            },
            |role| {
                tried_roles.push(role);
                Ok("default")
            },
        )
        .unwrap();
        assert_eq!(chosen, "explicit-usb-dac");
        assert!(tried_roles.is_empty());

        // When explicit ID fails or is absent, try eMultimedia first, then eConsole.
        let mut roles = Vec::new();
        let chosen_multimedia = resolve_with_fallback(
            Some("missing-id"),
            |_| Err::<&str, &str>("disconnected"),
            |role| {
                roles.push(role);
                if role == eMultimedia {
                    Ok("usb-multimedia")
                } else {
                    Ok("console-speaker")
                }
            },
        )
        .unwrap();
        assert_eq!(chosen_multimedia, "usb-multimedia");
        assert_eq!(roles, vec![eMultimedia]);

        // When eMultimedia fails, fall back to eConsole.
        let mut fallback_roles = Vec::new();
        let chosen_console = resolve_with_fallback(
            None,
            |_| Err::<&str, &str>("unused"),
            |role| {
                fallback_roles.push(role);
                if role == eConsole {
                    Ok("console-fallback")
                } else {
                    Err("no multimedia")
                }
            },
        )
        .unwrap();
        assert_eq!(chosen_console, "console-fallback");
        assert_eq!(fallback_roles, vec![eMultimedia, eConsole]);

        // When both fail, return explicit error.
        let err = resolve_with_fallback(
            None,
            |_| Err::<&str, &str>("unused"),
            |_| Err("no audio endpoints"),
        )
        .unwrap_err();
        assert_eq!(err, "no audio endpoints");
    }
}
