use crate::phone_bridge::continuity::CLEAN_LINKS;
#[cfg(windows)]
use crate::platform::windows::power_tools_host as host;
use crate::settings::Settings;
use std::sync::atomic::Ordering;
use tauri::AppHandle;

pub fn deadline<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    use serde::Deserialize;
    Ok(serde_json::Value::deserialize(d)?
        .as_u64()
        .unwrap_or_default())
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(PartialEq, Debug)]
pub enum Awake {
    Off,
    Timed(u32),
    Always,
}
pub fn timer(end: u64, time: u64) -> Awake {
    match end {
        1 => Awake::Always,
        n if n > time && n - time <= 7200 => Awake::Timed(((n - time) * 1000) as u32),
        _ => Awake::Off,
    }
}
pub fn registration(enabled: bool, ok: bool) -> &'static str {
    if !enabled {
        "Off"
    } else if ok {
        "Registered"
    } else {
        "Unavailable · possible shortcut conflict"
    }
}
pub fn start(app: &AppHandle, s: &Settings) {
    CLEAN_LINKS.store(s.clean_tracking_links, Ordering::Relaxed);
    #[cfg(windows)]
    host::start(app);
}
pub fn configure(app: &AppHandle, a: &Settings, b: &Settings) {
    CLEAN_LINKS.store(b.clean_tracking_links, Ordering::Relaxed);
    #[cfg(windows)]
    if (
        a.mic_hotkey,
        a.pin_hotkey,
        a.plain_paste_hotkey,
        a.push_selection_hotkey,
        a.phone_bridge_enabled,
        a.caps_hud,
        a.awake_until,
    ) != (
        b.mic_hotkey,
        b.pin_hotkey,
        b.plain_paste_hotkey,
        b.push_selection_hotkey,
        b.phone_bridge_enabled,
        b.caps_hud,
        b.awake_until,
    ) {
        let _ = host::request(app, false);
    }
}
pub fn stop(app: &AppHandle) {
    #[cfg(windows)]
    host::stop(app)
}
#[tauri::command]
pub fn power_action(
    app: AppHandle,
    window: tauri::WebviewWindow,
    action: String,
    minutes: Option<u32>,
) -> Result<(), String> {
    if !matches!(window.label(), "notch" | "settings") {
        return Err("Local controls required".into());
    }
    match action.as_str() {
        "awake" => {
            let until = match minutes {
                Some(0) => 0,
                Some(1) => 1,
                Some(m @ (30 | 60 | 120)) => now() + u64::from(m) * 60,
                _ => return Err("Invalid duration".into()),
            };
            crate::preferences::change(
                &app,
                move |s| s.patch(serde_json::json!({"awake_until":until})),
                None,
            )?;
            Ok(())
        }
        #[cfg(windows)]
        "status" | "mic" => host::request(&app, action == "mic"),
        _ => Err("Unavailable".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expiry_cancel() {
        assert_eq!(timer(200, 199), Awake::Timed(1000));
        assert_eq!(timer(200, 200), Awake::Off);
        assert_eq!(timer(0, 100), Awake::Off);
        assert_eq!(timer(1, 100), Awake::Always);
        assert_eq!(timer(u64::MAX, 100), Awake::Off)
    }
    #[test]
    fn conflicts() {
        assert_eq!(registration(false, false), "Off");
        assert_eq!(registration(true, true), "Registered");
        assert!(registration(true, false).contains("conflict"))
    }
    #[test]
    fn roundtrip() {
        let s = Settings::default();
        assert!(s.caps_hud && s.clean_tracking_links);
        let next=s.patch(serde_json::json!({"mic_hotkey":false,"awake_until":1,"caps_hud":false,"clean_tracking_links":false})).unwrap();
        assert!(!next.mic_hotkey && !next.caps_hud && !next.clean_tracking_links);
        assert_eq!(next.awake_until, 1);
        assert_eq!(
            serde_json::from_value::<Settings>(serde_json::to_value(&next).unwrap()).unwrap(),
            next
        )
    }
}

pub fn overlay(name: &str) -> bool {
    matches!(name, "notch" | "dock" | "taskbar-island" | "start-drawer")
        || name.starts_with("pin-overlay-")
}
#[derive(Default)]
pub struct Battery {
    pub low: bool,
    pub high: bool,
}
impl Battery {
    pub fn observe(&mut self, p: u8, ac: bool, s: &Settings) -> Option<String> {
        if !s.battery_alerts_enabled || p > 100 {
            return None;
        }
        let low = s.battery_low_alert_pct.clamp(1, 49);
        let high = s.battery_high_alert_pct.clamp(51, 100);
        if p >= low + 3 {
            self.low = false
        }
        if p <= high - 3 {
            self.high = false
        }
        if !ac && p <= low && !self.low {
            self.low = true;
            Some(format!("Battery {p}% — Plug in soon"))
        } else if ac && p >= high && !self.high {
            self.high = true;
            Some(format!("Battery {p}% — Unplug to preserve health"))
        } else {
            None
        }
    }
}
#[test]
fn crossings() {
    let mut b = Battery::default();
    let s = Settings::default();
    for (ac, seq) in [(false, [15, 16, 15, 18, 15]), (true, [85, 84, 85, 82, 85])] {
        assert_eq!(
            seq.map(|p| b.observe(p, ac, &s).is_some()),
            [true, false, false, false, true]
        )
    }
    assert!([
        "notch",
        "dock",
        "taskbar-island",
        "start-drawer",
        "pin-overlay-3"
    ]
    .into_iter()
    .all(overlay));
    assert!(!overlay("settings"));
}
