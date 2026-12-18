//! Poll the OS pointer, not WebView mouse messages: ignored windows receive no such messages.
//! No region, layered bitmap, background color, or working-set manipulation.
use crate::features::notch::behavior::NotchBox;
use std::{
    sync::{mpsc, Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::{ipc::Channel, WebviewWindow};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{
        HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        WindowsAndMessaging::{GetCursorPos, GetWindowRect},
    },
};

const POLL: Duration = Duration::from_millis(40);
struct Inputs {
    visible: bool,
    stopping: bool,
    channel: Option<Channel<&'static str>>,
    last_edge: Option<bool>,
    shape: NotchBox,
    shape_seq: u64,
}
struct Shared {
    inputs: Mutex<Inputs>,
    wake: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

pub struct Monitor {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Monitor {
    pub fn start(win: WebviewWindow) -> Result<Self, String> {
        // Resolve the HWND once on the event-loop thread. No synchronous Tauri
        // lookups in the worker: stopping/joining it from that thread cannot deadlock.
        let hwnd = win.hwnd().map_err(|e| format!("get notch HWND: {e}"))?.0;
        if hwnd.is_null() {
            return Err("null notch HWND".into());
        }
        win.set_ignore_cursor_events(true)
            .map_err(|e| format!("initial click-through: {e}"))?;
        let hwnd = hwnd as usize;
        let shared = Arc::new(Shared {
            inputs: Mutex::new(Inputs {
                visible: false,
                stopping: false,
                channel: None,
                last_edge: None,
                shape: NotchBox::IDLE,
                shape_seq: 0,
            }),
            wake: Condvar::new(),
        });
        let work = Arc::clone(&shared);
        let (ready, received) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("notch-cursor".into())
            .spawn(move || {
                // Both APIs below must see physical, non-virtualized screen coordinates.
                // This thread has no other consumers and exits with this DPI context.
                let previous = unsafe {
                    SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
                };
                if previous.is_null() {
                    let _ = ready.send(Err(format!(
                        "set cursor thread DPI context: {}",
                        std::io::Error::last_os_error()
                    )));
                    return;
                }
                if ready.send(Ok(())).is_ok() {
                    poll(&work, &win, hwnd as HWND);
                }
            })
            .map_err(|e| format!("start cursor monitor: {e}"))?;
        received.recv().map_err(|e| e.to_string())??;
        Ok(Self {
            shared,
            worker: Mutex::new(Some(worker)),
        })
    }

    pub fn connect(&self, edges: Channel<&'static str>) -> Result<u32, String> {
        let mut input = lock(&self.shared.inputs);
        if input.stopping {
            return Err("cursor monitor is stopping".into());
        }
        let session = edges.id();
        input.channel = Some(edges);
        input.last_edge = None; // First real sample synchronizes even a motionless cursor.
        input.shape = NotchBox::IDLE;
        input.shape_seq = 0;
        self.shared.wake.notify_one();
        Ok(session)
    }

    pub fn shape(&self, session: u32, seq: u64, shape: NotchBox) {
        let mut i = lock(&self.shared.inputs);
        if i.channel.as_ref().map(Channel::id) == Some(session) && seq > i.shape_seq {
            i.shape_seq = seq;
            i.shape = shape; // Only a snapshot, never a wake or a native window write.
        }
    }

    pub fn visible(&self, visible: bool) {
        let mut i = lock(&self.shared.inputs);
        if i.visible == visible {
            return;
        }
        i.visible = visible;
        i.last_edge = None;
        if !visible {
            if let Some(c) = &i.channel {
                if let Err(e) = c.send("hidden") {
                    eprintln!("[notch] deliver hidden edge: {e}");
                }
            }
        }
        self.shared.wake.notify_one();
    }

    pub fn stop(&self) {
        {
            let mut i = lock(&self.shared.inputs);
            i.stopping = true;
            // Drop the channel (and its webview reference) while the window still exists.
            i.channel.take();
            self.shared.wake.notify_one();
        }
        if let Some(worker) = lock(&self.worker).take() {
            if worker.join().is_err() {
                eprintln!("[notch] cursor monitor terminated unexpectedly");
            }
        }
    }
}

// Also signal a parked worker if setup aborts and its owner is dropped.
// Normal tray Quit / RunEvent::Exit explicitly joins the thread via stop().
impl Drop for Monitor {
    fn drop(&mut self) {
        lock(&self.shared.inputs).stopping = true;
        self.shared.wake.notify_one();
    }
}

fn hit(hwnd: HWND, shape: NotchBox) -> Result<bool, String> {
    let mut pos = POINT::default();
    let mut rect = RECT::default();
    // SAFETY: no mutation of the window. HWND is valid until the app closes;
    // an inaccessible window/input desktop returns an error (treated as outside).
    if unsafe { GetCursorPos(&mut pos) } == 0 {
        return Err(format!("GetCursorPos: {}", std::io::Error::last_os_error()));
    }
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err(format!(
            "GetWindowRect: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(shape.contains(
        [rect.left, rect.top, rect.right, rect.bottom],
        [pos.x, pos.y],
    ))
}

fn poll(shared: &Shared, win: &WebviewWindow, hwnd: HWND) {
    let mut ignored = true; // set synchronously before this thread started
    let mut previous_failure = None;
    let mut i = lock(&shared.inputs);
    loop {
        while !i.stopping && (!i.visible || i.channel.is_none()) {
            i = shared.wake.wait(i).unwrap_or_else(|e| e.into_inner());
        }
        if i.stopping {
            break;
        }

        let mut error = None;
        let inside = hit(hwnd, i.shape).unwrap_or_else(|e| {
            error = Some(e);
            false
        });
        let desired = !inside;
        if ignored != desired {
            match win.set_ignore_cursor_events(desired) {
                Ok(()) => ignored = desired,
                Err(e) => error = Some(format!("set_ignore_cursor_events({desired}): {e}")),
            }
        }
        // Independent of OS mouseenter/mouseleave delivery. These two Tauri
        // operations enqueue work on the main loop, not a blocking HWND query.
        if i.last_edge != Some(inside) {
            if let Some(c) = &i.channel {
                match c.send(if inside { "enter" } else { "leave" }) {
                    Ok(()) => i.last_edge = Some(inside),
                    Err(e) => error = Some(format!("send hover edge: {e}")),
                }
            }
        }
        if previous_failure != error {
            if let Some(e) = &error {
                eprintln!("[notch] cursor monitor: {e}");
            }
            previous_failure = error;
        }
        i = shared
            .wake
            .wait_timeout(i, POLL)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}
