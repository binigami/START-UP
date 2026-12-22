//! Per-App Volume Mixer backed by Windows Core Audio (`IAudioSessionManager2`,
//! `IAudioSessionControl2`, `ISimpleAudioVolume`) on the active `eMultimedia` render
//! endpoint (with explicit endpoint ID and `eConsole` fallback).
use crate::media_hud::types::AudioMixerSession;
use windows::{
    core::{Interface, GUID, PCWSTR, PWSTR},
    Win32::{
        Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK},
        Media::Audio::{
            eConsole, eMultimedia, eRender, AudioSessionStateActive, AudioSessionStateExpired,
            AudioSessionStateInactive, ERole, IAudioSessionControl2, IAudioSessionEnumerator,
            IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_MULTITHREADED,
        },
    },
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    },
};

const DEFAULT_ROLE_ORDER: [ERole; 2] = [eMultimedia, eConsole];

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr == S_OK || hr == S_FALSE {
            Ok(Self {
                should_uninit: true,
            })
        } else if hr == RPC_E_CHANGED_MODE {
            // Thread is already STA-initialized; do not call CoUninitialize.
            Ok(Self {
                should_uninit: false,
            })
        } else {
            Err(format!("COM initialization failed: 0x{:08X}", hr.0 as u32))
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

struct ProcessHandle(HANDLE);
impl Drop for ProcessHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

pub fn clamp_mixer_volume(v: f32) -> f32 {
    if !v.is_finite() {
        0.0
    } else {
        v.clamp(0.0, 1.0)
    }
}

/// Normalizes an executable path or filename into a human-friendly application name.
pub fn friendly_app_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "App".into();
    }
    let base = trimmed
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    let stem = if base.len() > 4 && base[base.len() - 4..].eq_ignore_ascii_case(".exe") {
        &base[..base.len() - 4]
    } else {
        base
    };
    let lower = stem.to_ascii_lowercase();
    match lower.as_str() {
        "chrome" => "Chrome".into(),
        "msedge" => "Edge".into(),
        "spotify" => "Spotify".into(),
        "discord" | "discordptb" | "discordcanary" => "Discord".into(),
        "code" | "code - insiders" => "VS Code".into(),
        "firefox" => "Firefox".into(),
        "brave" => "Brave".into(),
        "opera" | "opera_gx" => "Opera".into(),
        "vlc" => "VLC".into(),
        "obs64" | "obs32" => "OBS Studio".into(),
        "steam" | "steamwebhelper" => "Steam".into(),
        "teams" | "ms-teams" => "Teams".into(),
        "slack" => "Slack".into(),
        "zoom" => "Zoom".into(),
        "wmplayer" | "microsoft.media.player" | "music.ui" => "Media Player".into(),
        "audiodg" => "System Audio".into(),
        _ => {
            let cleaned = stem.replace(['_', '-'], " ");
            let mut out = String::with_capacity(cleaned.len());
            for (idx, word) in cleaned.split_whitespace().enumerate() {
                if idx > 0 {
                    out.push(' ');
                }
                let mut chars = word.chars();
                if let Some(first) = chars.next() {
                    out.extend(first.to_uppercase());
                    out.push_str(chars.as_str());
                }
            }
            if out.is_empty() {
                "App".into()
            } else {
                out
            }
        }
    }
}

/// Returns `true` when an audio session should be displayed in the per-app volume mixer.
/// Skips expired sessions and inactive system idle noise.
pub fn should_include_session(state_code: i32, is_system_sounds: bool, pid: u32) -> bool {
    if state_code == AudioSessionStateExpired.0 {
        return false;
    }
    let is_active = state_code == AudioSessionStateActive.0;
    let is_inactive = state_code == AudioSessionStateInactive.0;
    if !is_active && !is_inactive {
        return false;
    }
    if (is_system_sounds || pid == 0) && !is_active {
        return false;
    }
    true
}

fn process_image_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let _guard = ProcessHandle(h);
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) == 0 || len == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(path)
    }
}

fn activate_session_manager(
    explicit_id: Option<&str>,
) -> windows::core::Result<IAudioSessionManager2> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        if let Some(id) = explicit_id.filter(|s| !s.trim().is_empty()) {
            let wide = windows::core::HSTRING::from(id);
            if let Ok(dev) = enumerator.GetDevice(PCWSTR(wide.as_ptr())) {
                if let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                    return Ok(mgr);
                }
            }
        }
        let mut last_err = None;
        for role in DEFAULT_ROLE_ORDER {
            match enumerator
                .GetDefaultAudioEndpoint(eRender, role)
                .and_then(|dev| dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
            {
                Ok(mgr) => return Ok(mgr),
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.expect("DEFAULT_ROLE_ORDER is non-empty"))
    }
}

fn session_identifier(ctrl2: &IAudioSessionControl2, pid: u32) -> String {
    unsafe {
        if let Ok(pw) = ctrl2.GetSessionInstanceIdentifier() {
            let s = take_pwstr(pw);
            if !s.trim().is_empty() {
                return s;
            }
        }
        if let Ok(pw) = ctrl2.GetSessionIdentifier() {
            let s = take_pwstr(pw);
            if !s.trim().is_empty() {
                return s;
            }
        }
    }
    format!("pid:{pid}")
}

pub fn list_sessions() -> Result<Vec<AudioMixerSession>, String> {
    let _com = ComGuard::init()?;
    let manager = activate_session_manager(None)
        .map_err(|e| format!("Audio session manager unavailable: {e}"))?;
    let enumerator: IAudioSessionEnumerator = unsafe { manager.GetSessionEnumerator() }
        .map_err(|e| format!("Could not enumerate audio sessions: {e}"))?;
    let count = unsafe { enumerator.GetCount() }
        .map_err(|e| format!("Could not read audio session count: {e}"))?;

    let mut sessions = Vec::new();
    for i in 0..count {
        let Ok(ctrl) = (unsafe { enumerator.GetSession(i) }) else {
            continue;
        };
        let Ok(state) = (unsafe { ctrl.GetState() }) else {
            continue;
        };
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let Ok(simple_vol) = ctrl.cast::<ISimpleAudioVolume>() else {
            continue;
        };
        let pid = unsafe { ctrl2.GetProcessId() }.unwrap_or(0);
        let is_sys = unsafe { ctrl2.IsSystemSoundsSession() } == S_OK;
        if !should_include_session(state.0, is_sys, pid) {
            continue;
        }
        let session_id = session_identifier(&ctrl2, pid);
        let name = if is_sys {
            "System Sounds".into()
        } else if let Some(path) = process_image_name(pid) {
            friendly_app_name(&path)
        } else {
            let disp = unsafe { ctrl.GetDisplayName() }
                .map(take_pwstr)
                .unwrap_or_default();
            if !disp.trim().is_empty() && !disp.trim().starts_with('@') {
                friendly_app_name(&disp)
            } else {
                format!("App ({pid})")
            }
        };
        let volume = unsafe { simple_vol.GetMasterVolume() }
            .map(clamp_mixer_volume)
            .unwrap_or(1.0);
        let muted = unsafe { simple_vol.GetMute() }
            .map(|b| b.as_bool())
            .unwrap_or(false);
        let active = state == AudioSessionStateActive;
        sessions.push(AudioMixerSession {
            session_id,
            pid,
            name,
            volume,
            muted,
            active,
        });
    }

    sessions.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            .then_with(|| a.pid.cmp(&b.pid))
    });
    Ok(sessions)
}

fn with_session_volume<F>(session_id: &str, op: F) -> Result<(), String>
where
    F: FnOnce(&ISimpleAudioVolume) -> windows::core::Result<()>,
{
    if session_id.trim().is_empty() {
        return Err("Missing audio session ID".into());
    }
    let _com = ComGuard::init()?;
    let manager = activate_session_manager(None)
        .map_err(|e| format!("Audio session manager unavailable: {e}"))?;
    let enumerator: IAudioSessionEnumerator = unsafe { manager.GetSessionEnumerator() }
        .map_err(|e| format!("Could not enumerate audio sessions: {e}"))?;
    let count = unsafe { enumerator.GetCount() }
        .map_err(|e| format!("Could not read audio session count: {e}"))?;

    for i in 0..count {
        let Ok(ctrl) = (unsafe { enumerator.GetSession(i) }) else {
            continue;
        };
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let pid = unsafe { ctrl2.GetProcessId() }.unwrap_or(0);
        let id = session_identifier(&ctrl2, pid);
        if id == session_id {
            let simple_vol = ctrl
                .cast::<ISimpleAudioVolume>()
                .map_err(|e| format!("Session volume interface unavailable: {e}"))?;
            return op(&simple_vol).map_err(|e| format!("Could not update session audio: {e}"));
        }
    }
    Err("Audio session is no longer active".into())
}

pub fn set_session_volume(session_id: &str, volume: f32) -> Result<(), String> {
    let clamped = clamp_mixer_volume(volume);
    with_session_volume(session_id, |vol| unsafe {
        vol.SetMasterVolume(clamped, &GUID::zeroed())
    })
}

pub fn set_session_mute(session_id: &str, muted: bool) -> Result<(), String> {
    with_session_volume(session_id, |vol| unsafe {
        vol.SetMute(muted, &GUID::zeroed())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_name_normalizes_known_and_custom_executables() {
        assert_eq!(friendly_app_name(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), "Chrome");
        assert_eq!(friendly_app_name("msedge.exe"), "Edge");
        assert_eq!(friendly_app_name("Spotify.exe"), "Spotify");
        assert_eq!(friendly_app_name("Discord.exe"), "Discord");
        assert_eq!(friendly_app_name(r"C:\Users\dev\AppData\Local\Programs\Microsoft VS Code\Code.exe"), "VS Code");
        assert_eq!(friendly_app_name("firefox.exe"), "Firefox");
        assert_eq!(friendly_app_name("obs64.exe"), "OBS Studio");
        assert_eq!(friendly_app_name("my_custom-player.exe"), "My Custom Player");
        assert_eq!(friendly_app_name("   "), "App");
    }

    #[test]
    fn volume_clamping_handles_bounds_and_non_finite() {
        assert_eq!(clamp_mixer_volume(-0.4), 0.0);
        assert_eq!(clamp_mixer_volume(0.0), 0.0);
        assert_eq!(clamp_mixer_volume(0.65), 0.65);
        assert_eq!(clamp_mixer_volume(1.8), 1.0);
        assert_eq!(clamp_mixer_volume(f32::NAN), 0.0);
        assert_eq!(clamp_mixer_volume(f32::INFINITY), 0.0);
    }

    #[test]
    fn active_session_filtering_skips_expired_and_idle_system_noise() {
        assert!(should_include_session(AudioSessionStateActive.0, false, 1234));
        assert!(should_include_session(AudioSessionStateInactive.0, false, 1234));
        assert!(!should_include_session(AudioSessionStateExpired.0, false, 1234));
        assert!(!should_include_session(AudioSessionStateInactive.0, true, 0));
        assert!(!should_include_session(AudioSessionStateInactive.0, false, 0));
        assert!(should_include_session(AudioSessionStateActive.0, true, 0));
    }
}
