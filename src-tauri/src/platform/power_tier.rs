//! Demand-driven sampling. There is deliberately no polling thread, timer or startup probe.
//! The visible consumer owns its clock; About alone may request the more expensive process tree.
use crate::settings::{Reduce, Store};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow};

#[derive(Clone, Copy, Default)]
pub(super) struct Signals {
    pub on_ac: Option<bool>,
    pub saver: bool,
    pub fullscreen: bool,
    pub ram: Option<(u64, u64)>, // available, total
    pub cpu: Option<(u64, u64)>, // idle, total, same clock
}
#[derive(Default)]
pub(super) struct Footprint {
    pub host: Option<u64>,
    pub webview: Option<u64>,
    pub other: Option<u64>,
    pub measured: usize,
    pub processes: usize,
}
#[derive(Clone, Default)]
pub(super) struct Sample {
    pub signals: Signals,
    pub net: Option<Vec<(u64, u64, u64)>>, // stable NIC ID, ingress, egress
}
#[cfg(windows)]
use super::windows::health as os;
#[cfg(not(windows))]
mod os {
    use super::*;
    pub fn read(_with_net: bool) -> Sample {
        Sample::default()
    }
    pub fn footprint() -> Footprint {
        Footprint::default()
    }
}
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Modern,
    Standard,
    Legacy,
}
impl Tier {
    fn interval(self) -> u64 {
        match self {
            Self::Modern => 1000,
            Self::Standard => 4000,
            Self::Legacy => 4000,
        }
    }
}
const RAM_1_GIB: u64 = 1_u64 << 30;
const RAM_2_GIB: u64 = 2_u64 << 30;
const RAM_4_GIB: u64 = 4_u64 << 30;
const RAM_8_GIB: u64 = 8_u64 << 30;
const RAM_HYSTERESIS: u64 = 256_u64 << 20;

#[cfg(test)]
fn choose(setting: &str, s: Signals, quiet: bool, cpu: Option<f64>) -> Tier {
    choose_with_hysteresis(setting, s, quiet, cpu, None)
}
fn choose_with_hysteresis(
    setting: &str,
    s: Signals,
    quiet: bool,
    cpu: Option<f64>,
    prev: Option<Tier>,
) -> Tier {
    match setting {
        "legacy" => Tier::Legacy,
        "standard" => Tier::Standard,
        "modern" => Tier::Modern,
        _ => {
            if quiet || s.saver {
                return Tier::Legacy;
            }
            let base_cpu = if s.fullscreen || s.on_ac == Some(false) {
                75.0
            } else {
                80.0
            };
            let cpu_ceiling = if prev == Some(Tier::Standard) {
                base_cpu - 8.0
            } else {
                base_cpu
            };
            if let Some((available, total)) = s.ram.filter(|&(_, t)| t > 0) {
                if total <= RAM_4_GIB {
                    return Tier::Legacy;
                }
                let legacy_avail = if prev == Some(Tier::Legacy) {
                    RAM_1_GIB + RAM_HYSTERESIS
                } else {
                    RAM_1_GIB
                };
                if available < legacy_avail {
                    return Tier::Legacy;
                }
                if total <= RAM_8_GIB {
                    return Tier::Standard;
                }
                let std_avail = if prev == Some(Tier::Standard) {
                    RAM_2_GIB + RAM_HYSTERESIS
                } else {
                    RAM_2_GIB
                };
                if available < std_avail || cpu.is_some_and(|c| c >= cpu_ceiling) {
                    return Tier::Standard;
                }
                Tier::Modern
            } else if cpu.is_some_and(|c| c >= cpu_ceiling) {
                Tier::Standard
            } else {
                Tier::Modern
            }
        }
    }
}
#[derive(Serialize)]
pub struct Choice {
    pause_ambient: bool,
    tier: Tier,
    interval_ms: u64,
}
#[derive(Serialize)]
pub struct Snapshot {
    tier: Tier,
    interval_ms: u64,
    cpu_pct: Option<f64>,
    ram_pct: Option<f64>,
    ram_used: Option<u64>,
    ram_total: Option<u64>,
    net_down_bps: Option<f64>,
    net_up_bps: Option<f64>,
    gpu_pct: Option<f64>,
    host_bytes: Option<u64>,
    webview_bytes: Option<u64>,
    other_child_bytes: Option<u64>,
    process_tree_bytes: Option<u64>,
    process_count: usize,
    measured_processes: usize,
    scope: &'static str,
    studio_active: bool,
}
#[derive(Default)]
struct Baselines {
    previous: HashMap<String, (Instant, Sample)>,
    generations: HashMap<String, u64>,
    last_auto_tier: Option<Tier>,
}
impl Baselines {
    fn generation(&self, label: &str) -> u64 {
        self.generations.get(label).copied().unwrap_or_default()
    }
    fn clear(&mut self, label: &str) {
        let g = self.generations.entry(label.to_owned()).or_default();
        *g = g.wrapping_add(1);
        self.previous.remove(label);
        self.previous.remove(&format!("{label}:power"));
    }
    fn record(
        &mut self,
        label: &str,
        epoch: u64,
        key: String,
        now: Instant,
        s: &Sample,
    ) -> Option<(Duration, Sample)> {
        if self.generation(label) != epoch {
            return None;
        }
        if self.previous.get(&key).is_some_and(|(at, _)| *at >= now) {
            return None;
        }
        let old = self.previous.insert(key, (now, s.clone()))?;
        let dt = now.checked_duration_since(old.0)?;
        (dt >= Duration::from_millis(150) && dt < Duration::from_secs(30)).then_some((dt, old.1))
    }
}
#[derive(Default)]
pub struct Meter(Mutex<Baselines>);
pub fn release(app: &AppHandle, label: &str) {
    if let Some(m) = app.try_state::<Meter>() {
        m.0.lock().unwrap_or_else(|e| e.into_inner()).clear(label);
    }
}
fn generation(app: &AppHandle, label: &str) -> u64 {
    app.state::<Meter>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .generation(label)
}
fn allowed(label: &str) -> bool {
    matches!(
        label,
        "notch" | "dock" | "settings" | "wallpaper" | "widgets" | "taskbar-island" | "start-drawer"
    )
}
fn open(window: &WebviewWindow) -> Result<(), String> {
    if allowed(window.label())
        && window.is_visible().map_err(|e| e.to_string())?
        && !window.is_minimized().map_err(|e| e.to_string())?
    {
        Ok(())
    } else {
        Err("This view is not visible.".into())
    }
}
fn prefs(app: &AppHandle, reduced: bool) -> Result<(String, bool), String> {
    let st = app.state::<Store>();
    let s = st.current.lock().map_err(|_| "Settings unavailable.")?;
    Ok((
        s.performance_tier.clone(),
        s.reduce_motion_mode == Reduce::On || (s.reduce_motion_mode == Reduce::System && reduced),
    ))
}
fn cpu_delta(a: Option<(u64, u64)>, b: Option<(u64, u64)>) -> Option<f64> {
    let ((i0, t0), (i1, t1)) = (a?, b?);
    let t = t1.checked_sub(t0)?;
    let idle = i1.checked_sub(i0)?;
    (t > 0 && t >= idle).then(|| 100. * (t - idle) as f64 / t as f64)
}
fn net_delta(a: &Sample, b: &Sample, seconds: f64) -> Option<(f64, f64)> {
    if seconds <= 0. {
        return None;
    }
    let (p, n) = (a.net.as_ref()?, b.net.as_ref()?);
    // Do not produce a huge rate when adapters appear, resume, or reset counters.
    let mut count = 0;
    let (mut i, mut o) = (0u64, 0u64);
    for &(id, rx, tx) in n {
        if let Some(&(_, r, t)) = p.iter().find(|p| p.0 == id) {
            if let (Some(dr), Some(dt)) = (rx.checked_sub(r), tx.checked_sub(t)) {
                i = i.saturating_add(dr);
                o = o.saturating_add(dt);
                count += 1;
            }
        }
    }
    (count > 0 || (p.is_empty() && n.is_empty())).then(|| (i as f64 / seconds, o as f64 / seconds))
}
fn previous(
    app: &AppHandle,
    label: &str,
    epoch: u64,
    key: String,
    now: Instant,
    s: &Sample,
) -> Option<(Duration, Sample)> {
    app.state::<Meter>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record(label, epoch, key, now, s)
}
#[tauri::command]
pub fn performance_pause(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    if !allowed(window.label()) {
        return Err("Unknown view.".into());
    }
    release(&app, window.label());
    Ok(())
}
#[tauri::command]
pub async fn performance_tier(
    window: WebviewWindow,
    app: AppHandle,
    reduced: bool,
) -> Result<Choice, String> {
    open(&window)?;
    let (mode, quiet) = prefs(&app, reduced)?;
    let label = window.label().to_owned();
    let epoch = generation(&app, &label);
    tauri::async_runtime::spawn_blocking(move || {
        let s = os::read(false);
        let old = previous(
            &app,
            &label,
            epoch,
            format!("{label}:power"),
            Instant::now(),
            &s,
        );
        let mut cpu = old.and_then(|(_, p)| cpu_delta(p.signals.cpu, s.signals.cpu));
        // A foreground activation after a long idle needs a fresh CPU delta.
        // This is a bounded, off-UI one-shot, never an idle sampler.
        if mode == "auto" && !quiet && cpu.is_none() && s.signals.cpu.is_some() {
            std::thread::sleep(Duration::from_millis(160));
            if generation(&app, &label) == epoch {
                cpu = cpu_delta(s.signals.cpu, os::read(false).signals.cpu);
            }
        }
        let prev_tier = app
            .state::<Meter>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last_auto_tier;
        let tier = choose_with_hysteresis(&mode, s.signals, quiet, cpu, prev_tier);
        if mode == "auto" {
            app.state::<Meter>()
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .last_auto_tier = Some(tier);
        }
        Choice {
            pause_ambient: s.signals.fullscreen || s.signals.saver || s.signals.on_ac == Some(false),
            tier,
            interval_ms: tier.interval(),
        }
    })
    .await
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn performance_snapshot(
    window: WebviewWindow,
    app: AppHandle,
    reduced: bool,
    detail: bool,
) -> Result<Snapshot, String> {
    open(&window)?;
    let (mode, quiet) = prefs(&app, reduced)?;
    let label = window.label().to_owned();
    if detail && label != "settings" {
        return Err("Detailed footprint belongs in Settings.".into());
    }
    let epoch = generation(&app, &label);
    let studio_active = app.get_webview_window("settings").is_some();
    tauri::async_runtime::spawn_blocking(move ||{
        let s=os::read(true);let at=Instant::now();
        let old=previous(&app,&label,epoch,label.clone(),at,&s);
        let cpu_pct=old.as_ref().and_then(|(_,x)|cpu_delta(x.signals.cpu,s.signals.cpu));
        let net=old.as_ref().and_then(|(dt,x)|net_delta(x,&s,dt.as_secs_f64()));
        let prev_tier = app
            .state::<Meter>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last_auto_tier;
        let tier=choose_with_hysteresis(&mode,s.signals,quiet,cpu_pct,prev_tier);
        if mode == "auto" {
            app.state::<Meter>()
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .last_auto_tier = Some(tier);
        }
        let mem=s.signals.ram.filter(|(a,t)|*t>0&&a<=t);
        let f=if detail {os::footprint()}else{Footprint::default()};
        let total=f.host.zip(f.webview).zip(f.other).map(|((h,w),o)|h.saturating_add(w).saturating_add(o));
        Snapshot{tier,interval_ms:tier.interval(),cpu_pct,ram_pct:mem.map(|(a,t)|100.*(t-a) as f64/t as f64),ram_used:mem.map(|(a,t)|t-a),ram_total:mem.map(|(_,t)|t),
            net_down_bps:net.map(|v|v.0),net_up_bps:net.map(|v|v.1),gpu_pct:None,host_bytes:f.host,webview_bytes:f.webview,other_child_bytes:f.other,process_tree_bytes:total,
            process_count:f.processes,measured_processes:f.measured,studio_active,scope:"Private working set · host + descendants; unavailable if incomplete. CPU/RAM: system. Network: active physical adapters."}
    }).await.map_err(|e|e.to_string())
}
#[cfg(any(windows, test))]
pub(super) struct ProcessRow {
    pub pid: u32,
    pub parent: u32,
    pub webview: bool,
}
#[cfg(any(windows, test))]
pub(super) fn tree_pids(root: u32, rows: &[ProcessRow]) -> Vec<(u32, bool)> {
    use std::collections::{HashMap, HashSet};
    let mut by_parent: HashMap<u32, Vec<(u32, bool)>> = HashMap::new();
    for p in rows {
        if p.pid != p.parent {
            by_parent
                .entry(p.parent)
                .or_default()
                .push((p.pid, p.webview));
        }
    }
    let mut seen = HashSet::new();
    let mut stack = vec![(root, false)];
    let mut tree = Vec::new();
    while let Some((pid, w)) = stack.pop() {
        if seen.insert(pid) {
            tree.push((pid, w));
            if let Some(cs) = by_parent.get(&pid) {
                stack.extend(cs);
            }
        }
    }
    tree
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_tier_and_manual_overrides() {
        let mut s = Signals {
            on_ac: Some(true),
            ram: Some((8 << 30, 16 << 30)),
            ..Default::default()
        };
        assert_eq!(choose("auto", s, false, Some(1.)), Tier::Modern);
        assert_eq!(choose("auto", s, false, Some(80.)), Tier::Standard);
        s.fullscreen = true;
        assert_eq!(choose("auto", s, false, None), Tier::Modern);
        assert_eq!(choose("auto", s, false, Some(85.)), Tier::Standard);
        s.fullscreen = false;
        s.on_ac = Some(false);
        assert_eq!(choose("auto", s, false, None), Tier::Modern);
        assert_eq!(choose("auto", s, true, None), Tier::Legacy);
        // Battery Saver active -> Legacy
        s.saver = true;
        assert_eq!(choose("auto", s, false, None), Tier::Legacy);
        s.saver = false;
        // Available RAM < 1 GiB -> Legacy
        s.ram = Some((500 << 20, 16 << 30));
        assert_eq!(choose("auto", s, false, None), Tier::Legacy);
        // Available RAM < 2 GiB (but >= 1 GiB) on 16 GB -> Standard
        s.ram = Some((1500 << 20, 16 << 30));
        assert_eq!(choose("auto", s, false, None), Tier::Standard);
        // Manual overrides always win regardless of RAM / saver
        for (id, t) in [
            ("modern", Tier::Modern),
            ("standard", Tier::Standard),
            ("legacy", Tier::Legacy),
        ] {
            assert_eq!(choose(id, s, false, None), t)
        }
    }
    #[test]
    fn capacity_aware_ram_tiers_and_hysteresis() {
        // 4 GiB total -> Legacy
        let ram4 = Signals {
            on_ac: Some(true),
            ram: Some((2 << 30, 4 << 30)),
            ..Default::default()
        };
        assert_eq!(choose("auto", ram4, false, Some(15.)), Tier::Legacy);

        // 8 GiB total with >= 1 GiB available -> Standard (balanced low-end mode)
        for on_ac in [None, Some(true), Some(false)] {
            for available in [1200 << 20, 3 << 30] {
                let s = Signals {
                    on_ac,
                    ram: Some((available, 8 << 30)),
                    ..Default::default()
                };
                assert_eq!(choose("auto", s, false, Some(30.)), Tier::Standard);
                assert_eq!(
                    choose("auto", Signals { saver: true, ..s }, false, None),
                    Tier::Legacy
                );
            }
        }

        // 16 GiB with headroom -> Modern
        let ram16 = Signals {
            on_ac: Some(true),
            ram: Some((6 << 30, 16 << 30)),
            ..Default::default()
        };
        assert_eq!(choose("auto", ram16, false, Some(25.)), Tier::Modern);

        // Hysteresis near 2 GiB free RAM: stays Standard at 2.1 GiB, promotes at 2.3 GiB
        let near_2g = Signals {
            ram: Some(((2 << 30) + (100 << 20), 16 << 30)),
            ..Default::default()
        };
        assert_eq!(
            choose_with_hysteresis("auto", near_2g, false, Some(20.), Some(Tier::Standard)),
            Tier::Standard
        );
        let clear_2g = Signals {
            ram: Some(((2 << 30) + (300 << 20), 16 << 30)),
            ..Default::default()
        };
        assert_eq!(
            choose_with_hysteresis("auto", clear_2g, false, Some(20.), Some(Tier::Standard)),
            Tier::Modern
        );

        // Hysteresis near 1 GiB free RAM: stays Legacy at 1.1 GiB, promotes at 1.3 GiB
        let near_1g = Signals {
            ram: Some(((1 << 30) + (100 << 20), 16 << 30)),
            ..Default::default()
        };
        assert_eq!(
            choose_with_hysteresis("auto", near_1g, false, Some(20.), Some(Tier::Legacy)),
            Tier::Legacy
        );
        let clear_1g = Signals {
            ram: Some(((1 << 30) + (300 << 20), 16 << 30)),
            ..Default::default()
        };
        assert_eq!(
            choose_with_hysteresis("auto", clear_1g, false, Some(20.), Some(Tier::Legacy)),
            Tier::Standard
        );

        assert_eq!(
            choose("auto", Signals::default(), false, None),
            Tier::Modern
        );
    }

    #[test]
    fn rates_need_a_baseline_and_ignore_counter_resets() {
        assert_eq!(cpu_delta(None, Some((1, 2))), None);
        assert_eq!(cpu_delta(Some((10, 40)), Some((15, 60))), Some(75.));
        assert_eq!(cpu_delta(Some((10, 40)), Some((2, 6))), None);
        let p = Sample {
            net: Some(vec![(1, 40, 50), (2, 300, 500)]),
            ..Default::default()
        };
        let n = Sample {
            net: Some(vec![(1, 60, 56), (2, 0, 0), (9, 5_000, 9000)]),
            ..Default::default()
        };
        assert_eq!(net_delta(&p, &n, 2.), Some((10., 3.)));
        assert_eq!(net_delta(&p, &n, 0.), None);
    }
    #[test]
    fn process_tree_includes_nested_renderers_not_unrelated_browsers() {
        let rows = [
            (1, 0, false),
            (2, 1, true),
            (3, 2, true),
            (4, 1, false),
            (5, 88, true),
            (1, 3, false),
        ]
        .map(|(pid, parent, webview)| ProcessRow {
            pid,
            parent,
            webview,
        });
        let mut got = tree_pids(1, &rows);
        got.sort();
        assert_eq!(got, vec![(1, false), (2, true), (3, true), (4, false)]);
    }
    #[test]
    fn closing_a_view_invalidates_in_flight_samples_and_next_view_starts_cold() {
        let mut b = Baselines::default();
        let t = Instant::now();
        let s = Sample::default();
        let epoch = b.generation("settings");
        assert!(b
            .record("settings", epoch, "settings".into(), t, &s)
            .is_none());
        b.clear("settings");
        assert!(b
            .record(
                "settings",
                epoch,
                "settings".into(),
                t + Duration::from_secs(1),
                &s
            )
            .is_none());
        assert!(b.previous.is_empty());
        let next = b.generation("settings");
        assert_ne!(next, epoch);
        assert!(b
            .record(
                "settings",
                next,
                "settings".into(),
                t + Duration::from_secs(2),
                &s
            )
            .is_none());
        assert!(b
            .record(
                "settings",
                next,
                "settings".into(),
                t + Duration::from_secs(3),
                &s
            )
            .is_some());
    }
    #[cfg(not(windows))]
    #[test]
    fn unsupported_host_reports_unknown_for_measurements() {
        assert!(os::read(true).signals.cpu.is_none());
        let f = os::footprint();
        assert!(f.host.is_none() && f.webview.is_none());
    }
}
