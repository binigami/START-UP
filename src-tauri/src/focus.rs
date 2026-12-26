//! Event-driven Focus / Pomodoro timer state machine.
//! Emits `focus:updated` once per second only while running; zero background
//! timers exist when idle, paused, or complete.

use serde::Serialize;
use std::{
    sync::{Arc, Condvar, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

pub const MIN_CUSTOM_MINUTES: u32 = 1;
pub const MAX_CUSTOM_MINUTES: u32 = 180;
pub const MIN_CUSTOM_SECS: u32 = 5;
pub const MAX_CUSTOM_SECONDS_PART: u32 = 59;
pub const MAX_CUSTOM_SECS: u32 = MAX_CUSTOM_MINUTES * 60 + MAX_CUSTOM_SECONDS_PART;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    #[default]
    Idle,
    Running,
    Paused,
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FocusSnapshot {
    pub phase: Phase,
    pub preset: String,
    pub total_secs: u32,
    pub remaining_secs: u32,
    pub is_break: bool,
}

#[derive(Debug)]
struct Engine {
    phase: Phase,
    preset: String,
    total_secs: u32,
    base_remaining_secs: u32,
    started_at: Option<Instant>,
    is_break: bool,
    generation: u64,
    active_tick_gen: Option<u64>,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            preset: "25m".into(),
            total_secs: 25 * 60,
            base_remaining_secs: 25 * 60,
            started_at: None,
            is_break: false,
            generation: 0,
            active_tick_gen: None,
        }
    }
}

impl Engine {
    fn remaining_at(&self, now: Instant) -> u32 {
        match (self.phase, self.started_at) {
            (Phase::Running, Some(started)) => {
                let elapsed = now.saturating_duration_since(started).as_secs();
                let elapsed_u32 = u32::try_from(elapsed).unwrap_or(u32::MAX);
                self.base_remaining_secs.saturating_sub(elapsed_u32)
            }
            (Phase::Complete, _) => 0,
            _ => self.base_remaining_secs,
        }
    }

    fn snapshot_at(&self, now: Instant) -> FocusSnapshot {
        FocusSnapshot {
            phase: self.phase,
            preset: self.preset.clone(),
            total_secs: self.total_secs,
            remaining_secs: self.remaining_at(now),
            is_break: self.is_break,
        }
    }

    fn needs_tick(&self) -> bool {
        self.phase == Phase::Running
    }

    fn apply_preset(&mut self, preset: &str, minutes: Option<u32>) -> Result<(), String> {
        let (key, secs, is_break) = match preset.trim().to_ascii_lowercase().as_str() {
            "15m" => ("15m".to_string(), 15 * 60, false),
            "25m" => ("25m".to_string(), 25 * 60, false),
            "50m" => ("50m".to_string(), 50 * 60, false),
            "break" | "5m_break" | "5m" => ("break".to_string(), 5 * 60, true),
            "custom" => {
                let mins = minutes.ok_or("Custom duration requires minutes (1..180)")?;
                if !(MIN_CUSTOM_MINUTES..=MAX_CUSTOM_MINUTES).contains(&mins) {
                    return Err(format!(
                        "Custom duration must be between {MIN_CUSTOM_MINUTES} and {MAX_CUSTOM_MINUTES} minutes"
                    ));
                }
                ("custom".to_string(), mins * 60, false)
            }
            _ => return Err(format!("Unknown focus preset: {preset}")),
        };
        self.phase = Phase::Idle;
        self.preset = key;
        self.total_secs = secs;
        self.base_remaining_secs = secs;
        self.started_at = None;
        self.is_break = is_break;
        self.generation = self.generation.wrapping_add(1);
        Ok(())
    }

    fn apply_custom(&mut self, minutes: u32, seconds: u32) {
        let clamped_min = minutes.min(MAX_CUSTOM_MINUTES);
        let clamped_sec = seconds.min(MAX_CUSTOM_SECONDS_PART);
        let total = clamped_min
            .saturating_mul(60)
            .saturating_add(clamped_sec)
            .clamp(MIN_CUSTOM_SECS, MAX_CUSTOM_SECS);
        self.phase = Phase::Idle;
        self.preset = "custom".to_string();
        self.total_secs = total;
        self.base_remaining_secs = total;
        self.started_at = None;
        self.is_break = false;
        self.generation = self.generation.wrapping_add(1);
    }

    fn start_at(&mut self, now: Instant) {
        if self.phase == Phase::Complete || self.base_remaining_secs == 0 {
            self.base_remaining_secs = self.total_secs;
        }
        self.phase = Phase::Running;
        self.started_at = Some(now);
        self.generation = self.generation.wrapping_add(1);
    }

    fn pause_at(&mut self, now: Instant) {
        if self.phase != Phase::Running {
            return;
        }
        let rem = self.remaining_at(now);
        self.base_remaining_secs = rem;
        self.started_at = None;
        self.phase = if rem == 0 {
            Phase::Complete
        } else {
            Phase::Paused
        };
        self.generation = self.generation.wrapping_add(1);
    }

    fn resume_at(&mut self, now: Instant) {
        if self.phase != Phase::Paused {
            return;
        }
        if self.base_remaining_secs == 0 {
            self.phase = Phase::Complete;
            self.started_at = None;
        } else {
            self.phase = Phase::Running;
            self.started_at = Some(now);
        }
        self.generation = self.generation.wrapping_add(1);
    }

    fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.base_remaining_secs = self.total_secs;
        self.started_at = None;
        self.generation = self.generation.wrapping_add(1);
    }

    fn dismiss(&mut self) {
        if self.phase == Phase::Complete {
            self.reset();
        }
    }

    fn tick_at(&mut self, now: Instant, expected_gen: u64) -> Option<FocusSnapshot> {
        if self.generation != expected_gen || self.phase != Phase::Running {
            return None;
        }
        let rem = self.remaining_at(now);
        if rem == 0 {
            self.base_remaining_secs = 0;
            self.started_at = None;
            self.phase = Phase::Complete;
            self.generation = self.generation.wrapping_add(1);
        }
        Some(self.snapshot_at(now))
    }
}

pub struct FocusTimer {
    engine: Arc<Mutex<Engine>>,
    wake: Arc<Condvar>,
}

impl Default for FocusTimer {
    fn default() -> Self {
        Self {
            engine: Arc::new(Mutex::new(Engine::default())),
            wake: Arc::new(Condvar::new()),
        }
    }
}

impl FocusTimer {
    fn cancel_task(&self) {
        self.wake.notify_all();
    }

    fn ensure_tick(&self, app: &AppHandle, expected_gen: u64) {
        {
            let mut guard = self.engine.lock().unwrap_or_else(|e| e.into_inner());
            if guard.generation != expected_gen || !guard.needs_tick() {
                return;
            }
            if guard.active_tick_gen == Some(expected_gen) {
                // Already ticking for this exact running generation; never spawn a duplicate thread.
                return;
            }
            guard.active_tick_gen = Some(expected_gen);
        }
        self.wake.notify_all();
        let engine = Arc::clone(&self.engine);
        let wake = Arc::clone(&self.wake);
        let handle = app.clone();
        if std::thread::Builder::new()
            .name("focus-tick".into())
            .spawn(move || loop {
                let (snap, keep_going) = {
                    let mut guard = engine.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.generation != expected_gen || !guard.needs_tick() {
                        if guard.active_tick_gen == Some(expected_gen) {
                            guard.active_tick_gen = None;
                        }
                        break;
                    }
                    let (mut guard, _) = wake
                        .wait_timeout(guard, Duration::from_secs(1))
                        .unwrap_or_else(|e| e.into_inner());
                    match guard.tick_at(Instant::now(), expected_gen) {
                        Some(s) => {
                            let running = guard.needs_tick();
                            if !running && guard.active_tick_gen == Some(expected_gen) {
                                guard.active_tick_gen = None;
                            }
                            (Some(s), running)
                        }
                        None => {
                            if guard.active_tick_gen == Some(expected_gen) {
                                guard.active_tick_gen = None;
                            }
                            (None, false)
                        }
                    }
                };
                if let Some(s) = snap {
                    let _ = handle.emit("focus:updated", &s);
                }
                if !keep_going {
                    break;
                }
            })
            .is_err()
        {
            let mut guard = self.engine.lock().unwrap_or_else(|e| e.into_inner());
            if guard.active_tick_gen == Some(expected_gen) {
                guard.active_tick_gen = None;
            }
        }
    }
}

pub fn configure(app: &AppHandle, settings: &crate::settings::Settings) {
    if settings.focus_enabled {
        return;
    }
    if let Some(timer) = app.try_state::<FocusTimer>() {
        timer.cancel_task();
        let snap = {
            let mut guard = timer.engine.lock().unwrap_or_else(|e| e.into_inner());
            if guard.phase != Phase::Idle {
                guard.reset();
                Some(guard.snapshot_at(Instant::now()))
            } else {
                None
            }
        };
        if let Some(s) = snap {
            let _ = app.emit("focus:updated", &s);
        }
    }
}

pub fn stop(app: &AppHandle) {
    if let Some(timer) = app.try_state::<FocusTimer>() {
        {
            let mut guard = timer.engine.lock().unwrap_or_else(|e| e.into_inner());
            guard.generation = guard.generation.wrapping_add(1);
            guard.phase = Phase::Idle;
        }
        timer.cancel_task();
    }
}

#[tauri::command]
pub fn focus_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    preset: Option<String>,
    minutes: Option<u32>,
    seconds: Option<u32>,
) -> Result<FocusSnapshot, String> {
    if !matches!(window.label(), "notch" | "dock" | "settings" | "living-menu" | "widgets") {
        return Err("local shell or settings window required".into());
    }
    let cfg = crate::shelf::config(&app);
    let timer = app.state::<FocusTimer>();
    let now = Instant::now();
    let act = action.trim().to_ascii_lowercase();

    if matches!(act.as_str(), "snapshot" | "get") {
        let guard = timer.engine.lock().unwrap_or_else(|e| e.into_inner());
        return Ok(guard.snapshot_at(now));
    }

    if !cfg.focus_enabled && matches!(act.as_str(), "start" | "resume" | "toggle") {
        return Err("Focus timer is disabled".into());
    }

    let (snap, spawn_gen) = {
        let mut guard = timer.engine.lock().unwrap_or_else(|e| e.into_inner());
        match act.as_str() {
            "preset" => {
                let p = preset.as_deref().ok_or("Preset name required")?;
                guard.apply_preset(p, minutes)?;
            }
            "set_custom" => {
                guard.apply_custom(minutes.unwrap_or(0), seconds.unwrap_or(0));
            }
            "start" => {
                if let Some(p) = preset.as_deref() {
                    guard.apply_preset(p, minutes)?;
                } else if let Some(m) = minutes {
                    guard.apply_preset("custom", Some(m))?;
                }
                guard.start_at(now);
            }
            "pause" => guard.pause_at(now),
            "resume" => guard.resume_at(now),
            "toggle" => match guard.phase {
                Phase::Running => guard.pause_at(now),
                Phase::Paused => guard.resume_at(now),
                Phase::Idle | Phase::Complete => guard.start_at(now),
            },
            "reset" => guard.reset(),
            "dismiss" => guard.dismiss(),
            _ => return Err(format!("Unsupported focus action: {action}")),
        }
        let s = guard.snapshot_at(now);
        let gen = if guard.needs_tick() {
            Some(guard.generation)
        } else {
            None
        };
        (s, gen)
    };

    if let Some(g) = spawn_gen {
        timer.ensure_tick(&app, g);
    } else {
        timer.cancel_task();
    }
    let _ = app.emit("focus:updated", &snap);
    Ok(snap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_idle_and_zero_tick() {
        let engine = Engine::default();
        let snap = engine.snapshot_at(Instant::now());
        assert_eq!(snap.phase, Phase::Idle);
        assert_eq!(snap.preset, "25m");
        assert_eq!(snap.total_secs, 1500);
        assert_eq!(snap.remaining_secs, 1500);
        assert!(!snap.is_break);
        assert!(!engine.needs_tick());
    }

    #[test]
    fn presets_and_custom_bounds() {
        let mut engine = Engine::default();
        engine.apply_preset("15m", None).unwrap();
        assert_eq!(engine.total_secs, 900);
        assert!(!engine.is_break);

        engine.apply_preset("50m", None).unwrap();
        assert_eq!(engine.total_secs, 3000);
        assert!(!engine.is_break);

        engine.apply_preset("5m_break", None).unwrap();
        assert_eq!(engine.total_secs, 300);
        assert!(engine.is_break);
        assert_eq!(engine.preset, "break");

        engine.apply_preset("custom", Some(1)).unwrap();
        assert_eq!(engine.total_secs, 60);
        engine.apply_preset("custom", Some(180)).unwrap();
        assert_eq!(engine.total_secs, 180 * 60);

        assert!(engine.apply_preset("custom", Some(0)).is_err());
        assert!(engine.apply_preset("custom", Some(181)).is_err());
        assert!(engine.apply_preset("custom", None).is_err());
        assert!(engine.apply_preset("bogus", None).is_err());
        assert!(!engine.needs_tick());
    }

    #[test]
    fn state_transitions_and_completion() {
        let mut engine = Engine::default();
        engine.apply_preset("custom", Some(1)).unwrap();
        let t0 = Instant::now();
        engine.start_at(t0);
        assert_eq!(engine.phase, Phase::Running);
        assert!(engine.needs_tick());
        let g = engine.generation;

        // 25s elapsed
        let t1 = t0 + Duration::from_secs(25);
        let snap1 = engine.tick_at(t1, g).unwrap();
        assert_eq!(snap1.phase, Phase::Running);
        assert_eq!(snap1.remaining_secs, 35);

        // Pause stops ticking
        engine.pause_at(t1);
        assert_eq!(engine.phase, Phase::Paused);
        assert!(!engine.needs_tick());
        assert_eq!(engine.remaining_at(t1 + Duration::from_secs(10)), 35);
        // Stale generation tick ignored
        assert!(engine.tick_at(t1 + Duration::from_secs(10), g).is_none());

        // Resume and run to completion
        let t2 = t1 + Duration::from_secs(10);
        engine.resume_at(t2);
        assert_eq!(engine.phase, Phase::Running);
        assert!(engine.needs_tick());
        let g2 = engine.generation;

        let t3 = t2 + Duration::from_secs(35);
        let done = engine.tick_at(t3, g2).unwrap();
        assert_eq!(done.phase, Phase::Complete);
        assert_eq!(done.remaining_secs, 0);
        assert!(!engine.needs_tick());

        // Dismiss returns to Idle with full duration
        engine.dismiss();
        let idle = engine.snapshot_at(t3);
        assert_eq!(idle.phase, Phase::Idle);
        assert_eq!(idle.remaining_secs, 60);
        assert!(!engine.needs_tick());
    }

    #[test]
    fn reset_from_running_returns_idle_zero_tick() {
        let mut engine = Engine::default();
        let t0 = Instant::now();
        engine.start_at(t0);
        assert!(engine.needs_tick());
        engine.reset();
        assert_eq!(engine.phase, Phase::Idle);
        assert_eq!(engine.remaining_at(t0 + Duration::from_secs(50)), 1500);
        assert!(!engine.needs_tick());
    }

    #[test]
    fn custom_mm_ss_clamping_and_state_reset() {
        let mut engine = Engine::default();
        let t0 = Instant::now();
        engine.start_at(t0);
        assert!(engine.needs_tick());

        // Normal custom MM:SS (02:15 -> 135s)
        engine.apply_custom(2, 15);
        assert_eq!(engine.phase, Phase::Idle);
        assert_eq!(engine.preset, "custom");
        assert_eq!(engine.total_secs, 135);
        assert_eq!(engine.base_remaining_secs, 135);
        assert!(!engine.is_break);
        assert!(!engine.needs_tick());

        // Lower clamp: 00:00 and 00:04 -> 5s
        engine.apply_custom(0, 0);
        assert_eq!(engine.total_secs, MIN_CUSTOM_SECS);
        engine.apply_custom(0, 4);
        assert_eq!(engine.total_secs, MIN_CUSTOM_SECS);
        engine.apply_custom(0, 5);
        assert_eq!(engine.total_secs, 5);

        // Upper clamp: minutes > 180 and seconds > 59 -> 180:59 (10859s)
        engine.apply_custom(999, 99);
        assert_eq!(engine.total_secs, MAX_CUSTOM_SECS);
        assert_eq!(engine.total_secs, 180 * 60 + 59);

        // Seconds part clamps independently to 59
        engine.apply_custom(10, 85);
        assert_eq!(engine.total_secs, 10 * 60 + 59);
    }
}
