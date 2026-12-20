use crate::media_hud::{labels, types::*};
use windows::{
    core::{implement, IUnknown, Interface, GUID, HRESULT, PCWSTR, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{E_HANDLE, E_NOTIMPL, PROPERTYKEY},
        Media::Audio::{Endpoints::*, *},
        System::Com::{StructuredStorage::*, *},
        UI::Input::KeyboardAndMouse::{VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP},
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
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .and_then(|d| d.Activate(CLSCTX_ALL, None));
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
                        self.devices
                            .GetDefaultAudioEndpoint(eRender, eConsole)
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
    fn console() -> Result<IAudioEndpointVolume> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            devices
                .GetDefaultAudioEndpoint(eRender, eConsole)?
                .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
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

    // Stop on reaching or crossing the target. Never queue blind media keys
    // when Windows is slow to process input or another app changes volume.
    fn step_to(
        mut level: f32,
        target: f32,
        mut step: impl FnMut(bool) -> Result<f32>,
        mut key: impl FnMut(bool, f32) -> Result<f32>,
    ) -> Result<()> {
        let up = target > level;
        let mut keys = false;
        for _ in 0..128 {
            if (target - level).abs() < 0.005 || (target > level) != up {
                break;
            }
            if !keys {
                match step(up) {
                    Ok(next) if next != level => {
                        if (next > level) != up {
                            break;
                        }
                        level = next;
                        continue;
                    }
                    Ok(_) => {}
                    Err(err) if Self::unsupported(&err) => {}
                    Err(err) => return Err(err),
                }
                keys = true;
            }
            let next = key(up, level)?;
            if next == level || (next > level) != up {
                break;
            }
            level = next;
        }
        Ok(())
    }

    fn send_key<T: PartialEq>(
        key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY,
        previous: T,
        read: impl Fn() -> Result<T>,
    ) -> Result<T> {
        if !super::media_sessions::media_key(key) {
            return Err(windows::core::Error::from_thread());
        }
        for _ in 0..12 {
            let value = read()?;
            if value != previous {
                return Ok(value);
            }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        read()
    }

    fn set_scalar(e: &IAudioEndpointVolume, scalar: f32) -> Result<()> {
        let ctx = GUID::zeroed();
        unsafe {
            match e.SetMasterVolumeLevelScalar(scalar, &ctx) {
                Err(err) if Self::unsupported(&err) => {}
                result => return result,
            }
            // Endpoint steps preserve stereo balance on drivers without scalar writes.
            Self::step_to(
                e.GetMasterVolumeLevelScalar()?,
                scalar,
                |up| {
                    if up {
                        e.VolumeStepUp(&ctx)?;
                    } else {
                        e.VolumeStepDown(&ctx)?;
                    }
                    e.GetMasterVolumeLevelScalar()
                },
                |up, previous| {
                    Self::send_key(
                        if up { VK_VOLUME_UP } else { VK_VOLUME_DOWN },
                        previous,
                        || e.GetMasterVolumeLevelScalar(),
                    )
                },
            )
        }
    }

    fn set_muted(e: &IAudioEndpointVolume, muted: bool) -> Result<()> {
        unsafe {
            match e.SetMute(muted, &GUID::zeroed()) {
                Err(err) if Self::unsupported(&err) => {}
                result => return result,
            }
            let read = || e.GetMute().map(|v| v.as_bool());
            if read()? != muted {
                Self::send_key(VK_VOLUME_MUTE, !muted, read)?;
            }
            Ok(())
        }
    }

    fn volume_op(&mut self, change: Option<i32>, absolute: Option<u8>) -> Result<Volume> {
        if change.is_none() && absolute.is_none() {
            if let Some(e) = &self.endpoint {
                if let Ok(value) = Self::read_volume(e) {
                    return Ok(value);
                }
            }
            self.bind();
            return Self::read_volume(&Self::console()?);
        }

        // Resolve the requested state once so retrying after a device reset
        // cannot apply a relative change twice.
        let mut endpoint = Self::console().or_else(|_| Self::console())?;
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
            endpoint = Self::console()?;
            apply.write(&endpoint)?;
        }
        Self::read_volume(&endpoint).or_else(|_| Self::read_volume(&Self::console()?))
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::Error;

    #[test]
    fn endpoint_steps_stop_on_crossing_without_keys() {
        let mut levels = [0.48, 0.46].into_iter();
        Devices::step_to(
            0.50,
            0.47,
            |up| {
                assert!(!up);
                Ok(levels.next().unwrap())
            },
            |_, _| panic!("unexpected key"),
        )
        .unwrap();
        assert!(levels.next().is_none());
    }

    #[test]
    fn unsupported_steps_fall_back_once_and_stop_on_stall() {
        for code in [E_HANDLE, E_NOTIMPL] {
            let (mut steps, mut keys) = (0, 0);
            Devices::step_to(
                0.4,
                0.8,
                |_| {
                    steps += 1;
                    Err(Error::from_hresult(code))
                },
                |up, level| {
                    assert!(up);
                    keys += 1;
                    Ok(if keys == 1 { level + 0.02 } else { level })
                },
            )
            .unwrap();
            assert_eq!((steps, keys), (1, 2));
        }
    }

    #[test]
    fn invalidated_device_does_not_inject_keys() {
        let error = Devices::step_to(
            0.4,
            0.8,
            |_| Err(Error::from_hresult(AUDCLNT_E_DEVICE_INVALIDATED)),
            |_, _| panic!("unexpected key"),
        )
        .unwrap_err();
        assert_eq!(error.code(), AUDCLNT_E_DEVICE_INVALIDATED);
    }
}
