pub mod controller;
pub mod labels;
pub mod types;
use crate::settings::Settings;
use std::sync::{mpsc, Mutex};
use tauri::{AppHandle, Manager, WebviewWindow};
use types::Action;
pub enum Request {
    Configure(Box<Settings>),
    Action(Action, mpsc::Sender<Result<(), String>>),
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
                    Request::Action(_, tx) => {
                        let _ = tx.send(Err("Windows audio unavailable".into()));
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
#[tauri::command]
pub async fn media_finish(
    app: AppHandle,
    window: WebviewWindow,
    finish: String,
) -> Result<(), String> {
    if !matches!(window.label(), "notch" | "dock" | "settings") {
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
) -> Result<(), String> {
    if !matches!(window.label(), "notch" | "dock" | "settings") {
        return Err("local shell or settings window required".into());
    }
    let (tx, rx) = mpsc::channel();
    app.state::<Worker>().post(Request::Action(command, tx))?;
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(std::time::Duration::from_secs(8))
            .map_err(|_| "Media request timed out".to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}
