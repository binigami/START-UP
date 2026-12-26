pub mod controller;
pub mod labels;
pub mod types;
use crate::settings::Settings;
use std::sync::{mpsc, Mutex};
use tauri::{AppHandle, Manager, WebviewWindow};
use types::Action;
pub enum Request {
    Configure(Box<Settings>),
    Action(Action, Option<usize>, mpsc::Sender<Result<(), String>>),
    QueryPlaying(mpsc::Sender<bool>),
    CallPause(mpsc::Sender<Option<usize>>),
    CallResume(usize, mpsc::Sender<bool>),
    Exit,
}
pub struct Worker {
    send: mpsc::Sender<Request>,
    wake: Box<dyn Fn() + Send + Sync>,
    join: Mutex<Option<std::thread::JoinHandle<()>>>,
}
impl Worker {
    fn post(&self, r: Request) -> Result<(), String> {
        self.send.send(r).map_err(|_| "Media service unavailable")?;
        (self.wake)();
        Ok(())
    }
}
pub fn start(app: &AppHandle, s: &Settings) -> Worker {
    let (send, rx) = mpsc::channel();
    #[cfg(windows)]
    let (wake, join) = crate::platform::windows::media_sessions::start(app.clone(), s.clone(), rx);
    #[cfg(not(windows))]
    let (wake, join) = (
        || {},
        std::thread::spawn(move || {
            while let Ok(r) = rx.recv() {
                match r {
                    Request::Exit => break,
                    Request::Action(_, _, tx) => {
                        let _ = tx.send(Err("Windows audio unavailable".into()));
                    }
                    Request::CallPause(tx) => {
                        let _ = tx.send(None);
                    }
                    Request::QueryPlaying(tx) | Request::CallResume(_, tx) => {
                        let _ = tx.send(false);
                    }
                    _ => (),
                }
            }
        }),
    );
    Worker {
        send,
        wake: Box::new(wake),
        join: Mutex::new(Some(join)),
    }
}
pub fn configure(app: &AppHandle, s: &Settings) {
    let _ = app
        .state::<Worker>()
        .post(Request::Configure(Box::new(s.clone())));
}
pub fn stop(app: &AppHandle) {
    if let Some(w) = app.try_state::<Worker>() {
        let _ = w.post(Request::Exit);
        if let Ok(mut lock) = w.join.lock() {
            if let Some(j) = lock.take() {
                let _ = j.join();
            }
        }
    }
}

/// Returns true if an active Windows SMTC media session is currently playing.
pub fn is_playing(app: &AppHandle) -> bool {
    let Some(w) = app.try_state::<Worker>() else {
        return false;
    };
    let (tx, rx) = mpsc::channel();
    if w.post(Request::QueryPlaying(tx)).is_err() {
        return false;
    }
    rx.recv_timeout(std::time::Duration::from_millis(1200))
        .unwrap_or(false)
}

/// Pauses active SMTC playback if currently playing; returns the concrete paused `session_id`
/// receipt so call-end only resumes that exact still-paused player.
pub fn pause_for_call(app: &AppHandle) -> Option<usize> {
    let w = app.try_state::<Worker>()?;
    let (tx, rx) = mpsc::channel();
    if w.post(Request::CallPause(tx)).is_err() {
        return None;
    }
    rx.recv_timeout(std::time::Duration::from_millis(1500))
        .ok()
        .flatten()
}

/// Resumes ONLY the exact SMTC `session_id` paused by `pause_for_call` if it is still paused.
pub fn resume_from_call(app: &AppHandle, session_id: usize) -> bool {
    let Some(w) = app.try_state::<Worker>() else {
        return false;
    };
    let (tx, rx) = mpsc::channel();
    if w.post(Request::CallResume(session_id, tx)).is_err() {
        return false;
    }
    rx.recv_timeout(std::time::Duration::from_millis(1500))
        .unwrap_or(false)
}
#[tauri::command]
pub async fn media_finish(
    app: AppHandle,
    window: WebviewWindow,
    finish: String,
) -> Result<(), String> {
    if !matches!(
        window.label(),
        "notch" | "dock" | "settings" | "widgets"
    ) {
        return Err("local shell or settings window required".into());
    }
    if !matches!(finish.as_str(), "adaptive" | "frosted" | "liquid") {
        return Err("Unknown finish".into());
    }
    crate::preferences::change(
        &app,
        move |s| s.patch(serde_json::json!({"media_surface_finish":finish})),
        None,
    )
    .map(|_| ())
}
#[tauri::command]
pub async fn media_action(
    app: AppHandle,
    window: WebviewWindow,
    command: Action,
    session_id: Option<usize>,
) -> Result<(), String> {
    if !window.label().starts_with("living-") && !matches!(
        window.label(),
        "notch" | "dock" | "settings" | "widgets"
    ) {
        return Err("local shell or settings window required".into());
    }
    let (tx, rx) = mpsc::channel();
    app.state::<Worker>()
        .post(Request::Action(command, session_id, tx))?;
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(std::time::Duration::from_secs(8))
            .map_err(|_| "Media request timed out".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

fn guard_mixer_caller(window: &WebviewWindow) -> Result<(), String> {
    if !matches!(window.label(), "notch" | "dock" | "settings" | "living-menu") {
        return Err("local shell or settings window required".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn audio_mixer_list(
    window: WebviewWindow,
) -> Result<Vec<types::AudioMixerSession>, String> {
    guard_mixer_caller(&window)?;
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(crate::platform::windows::audio_mixer::list_sessions)
            .await
            .map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        Err("Per-app audio mixer is only available on Windows".into())
    }
}

#[tauri::command]
pub async fn audio_mixer_set_volume(
    window: WebviewWindow,
    session_id: String,
    volume: f32,
) -> Result<(), String> {
    guard_mixer_caller(&window)?;
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || {
            crate::platform::windows::audio_mixer::set_session_volume(&session_id, volume)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = (session_id, volume);
        Err("Per-app audio mixer is only available on Windows".into())
    }
}

#[tauri::command]
pub async fn audio_mixer_set_mute(
    window: WebviewWindow,
    session_id: String,
    muted: bool,
) -> Result<(), String> {
    guard_mixer_caller(&window)?;
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || {
            crate::platform::windows::audio_mixer::set_session_mute(&session_id, muted)
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = (session_id, muted);
        Err("Per-app audio mixer is only available on Windows".into())
    }
}

#[tauri::command]
pub async fn resume_unplug(app: AppHandle, window: tauri::WebviewWindow, id: String) -> bool {
    window.label() == "notch" && id.parse().is_ok_and(|key| resume_from_call(&app, key))
}
