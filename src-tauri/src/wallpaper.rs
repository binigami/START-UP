//! Native Desktop Live Wallpaper Engine: lazy WebView lifecycle (0 MB RAM / 0% CPU
//! when disabled), narrow asset scoping, auto-pause policy, and Tauri IPC commands.
use crate::{
    platform::{dialog, storage},
    preferences::{self, settings_only},
    settings::{
        wallpaper_fields::{
            clamp_wallpaper_dim, is_wallpaper_video_ext, valid_wallpaper_path, wallpaper_media_ext,
        },
        Settings, Store,
    },
    shells,
    skins::{archive::verify_video_magic, builtin, manifest::SkinTokens, SkinStore},
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use image::ImageFormat;
use serde::Serialize;
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const MAX_CUSTOM_VIDEO_BYTES: u64 = 512 * 1024 * 1024;
const MAX_CUSTOM_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
static PICKER_BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WallpaperPowerState {
    pub paused: bool,
    pub reason: String,
}

impl Default for WallpaperPowerState {
    fn default() -> Self {
        Self {
            paused: false,
            reason: "active".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct PausePolicyInput {
    pub manual_paused: bool,
    pub pause_fullscreen: bool,
    pub pause_maximized: bool,
    pub pause_battery: bool,
    pub is_fullscreen: bool,
    pub is_maximized: bool,
    pub on_battery: bool,
}

/// Pure, deterministic pause policy evaluator.
pub fn evaluate_pause_policy(input: PausePolicyInput) -> WallpaperPowerState {
    if input.manual_paused {
        WallpaperPowerState {
            paused: true,
            reason: "manual".into(),
        }
    } else if input.pause_fullscreen && input.is_fullscreen {
        WallpaperPowerState {
            paused: true,
            reason: "fullscreen".into(),
        }
    } else if input.pause_maximized && input.is_maximized {
        WallpaperPowerState {
            paused: true,
            reason: "maximized".into(),
        }
    } else if input.pause_battery && input.on_battery {
        WallpaperPowerState {
            paused: true,
            reason: "battery".into(),
        }
    } else {
        WallpaperPowerState {
            paused: false,
            reason: "active".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WallpaperState {
    pub enabled: bool,
    pub mode: String,
    pub fit: String,
    pub dim: f32,
    pub muted: bool,
    pub monitor: String,
    pub pause_fullscreen: bool,
    pub pause_maximized: bool,
    pub pause_battery: bool,
    pub power_state: WallpaperPowerState,
    pub source_kind: String,
    pub skin_id: String,
    pub skin_name: String,
    pub preset: String,
    pub custom_path: Option<String>,
    pub custom_filename: Option<String>,
    pub media_path: Option<String>,
    pub image_data_url: Option<String>,
    pub playback_error: Option<String>,
    pub tokens: SkinTokens,
}

#[derive(Default)]
struct Inner {
    interactions: u8,
    resume_after: Option<Instant>,
    paused_since: Option<Instant>,
    suspend_requested: bool,
    manual_paused: bool,
    last_power_state: WallpaperPowerState,
    active_hwnd: usize,
    granted_asset_paths: HashSet<PathBuf>,
    monitor_rect: [i32; 4],
    last_attached_rect: Option<[i32; 4]>,
    last_error: Option<String>,
    spawning: bool,
    watcher_stop: Option<Arc<AtomicBool>>,
    watcher_thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub struct WallpaperManager {
    inner: Mutex<Inner>,
}

fn read_image_data_url_bounded(path: &Path, ext: &str) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || storage::linked(&meta) || meta.len() == 0 || meta.len() > MAX_CUSTOM_IMAGE_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let mime = match ext {
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", B64.encode(&bytes)))
}

fn validate_custom_media_file(src: &Path) -> Result<String, String> {
    let raw = src.to_str().ok_or("Unsupported filename encoding.")?;
    if !valid_wallpaper_path(raw) {
        return Err("Choose a local MP4, WebM, GIF, WebP, PNG, or JPG file on a local drive.".into());
    }
    #[cfg(windows)]
    storage::local_drive(src)?;

    let meta_orig = fs::symlink_metadata(src).map_err(|e| format!("Inspect selected file: {e}"))?;
    if storage::linked(&meta_orig) {
        return Err("Symbolic links and reparse points are not allowed for wallpaper media.".into());
    }

    let actual = src
        .canonicalize()
        .map_err(|e| format!("Resolve selected file: {e}"))?;
    let display = actual.to_str().ok_or("Unsupported filename encoding.")?;
    #[cfg(windows)]
    let display = {
        let d = display.strip_prefix(r"\\?\").unwrap_or(display);
        storage::local_drive(Path::new(d))?;
        d
    };
    if !valid_wallpaper_path(display) {
        return Err("Choose a regular local wallpaper video or image.".into());
    }
    let ext = wallpaper_media_ext(display).ok_or("Unsupported wallpaper file extension.")?;

    let mut file = File::open(&actual).map_err(|e| format!("Open wallpaper file: {e}"))?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    let max_bytes = if is_wallpaper_video_ext(ext) {
        MAX_CUSTOM_VIDEO_BYTES
    } else {
        MAX_CUSTOM_IMAGE_BYTES
    };
    if !meta.is_file() || meta.len() == 0 || meta.len() > max_bytes {
        return Err(format!(
            "Choose a non-empty file of {} MiB or less.",
            max_bytes / (1024 * 1024)
        ));
    }

    let header_len = meta.len().min(4096) as usize;
    let mut header = vec![0u8; header_len];
    file.read_exact(&mut header)
        .map_err(|e| format!("Read wallpaper file header: {e}"))?;

    if is_wallpaper_video_ext(ext) {
        verify_video_magic(display, &header)?;
    } else {
        let expected = match ext {
            "png" => ImageFormat::Png,
            "webp" => ImageFormat::WebP,
            "jpg" | "jpeg" => ImageFormat::Jpeg,
            "gif" => ImageFormat::Gif,
            _ => return Err("Unsupported image format.".into()),
        };
        let guessed = image::guess_format(&header)
            .map_err(|_| format!("Selected file is not a valid .{ext} image."))?;
        if guessed != expected {
            return Err(format!("Selected file contents do not match '.{ext}'."));
        }
    }

    Ok(display.to_owned())
}

fn resolve_monitor_rect(app: &AppHandle, monitor_id: &str) -> [i32; 4] {
    if let Ok(list) = shells::monitors(app) {
        let chosen = if monitor_id == "primary" {
            list.iter().find(|m| m.primary).or_else(|| list.first())
        } else {
            list.iter()
                .find(|m| m.id == monitor_id)
                .or_else(|| list.iter().find(|m| m.primary))
                .or_else(|| list.first())
        };
        if let Some(m) = chosen {
            return [m.x, m.y, m.width as i32, m.height as i32];
        }
    }
    [0, 0, 1920, 1080]
}

/// Grants narrow single-file Tauri asset-protocol scope to a validated local
/// media file. Never calls `forbid_file` on user-selected paths because Tauri's
/// `FsScope` permanently prioritizes `forbidden_patterns` over `allowed_patterns`
/// for the process lifetime, which would break switching Custom -> Skin -> Custom.
fn update_asset_scope(app: &AppHandle, manager: &WallpaperManager, next_path: Option<PathBuf>) {
    let Some(p) = next_path else {
        return;
    };
    {
        let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.granted_asset_paths.contains(&p) {
            return;
        }
    }
    if let Err(e) = app.asset_protocol_scope().allow_file(&p) {
        eprintln!("[wallpaper] allow asset file failed: {e}");
    } else {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.granted_asset_paths.insert(p);
    }
}

fn build_disabled_state(
    s: &Settings,
    skin_id: String,
    skin_name: String,
    preset: String,
    custom_filename: Option<String>,
    tokens: SkinTokens,
) -> WallpaperState {
    WallpaperState {
        enabled: false,
        mode: s.wallpaper_mode.clone(),
        fit: s.wallpaper_fit.clone(),
        dim: clamp_wallpaper_dim(s.wallpaper_dim),
        muted: s.wallpaper_muted,
        monitor: s.wallpaper_monitor.clone(),
        pause_fullscreen: s.wallpaper_pause_fullscreen,
        pause_maximized: s.wallpaper_pause_maximized,
        pause_battery: s.wallpaper_pause_battery,
        power_state: WallpaperPowerState::default(),
        source_kind: "css".into(),
        skin_id,
        skin_name,
        preset,
        custom_path: s.wallpaper_custom_path.clone(),
        custom_filename,
        media_path: None,
        image_data_url: None,
        playback_error: None,
        tokens,
    }
}

pub fn build_state(app: &AppHandle, s: &Settings) -> WallpaperState {
    let manager = app.state::<WallpaperManager>();
    let skin_store = app.state::<SkinStore>();
    let resolved_skin = skin_store.resolve_surface("wallpaper", &s.skin_slots);
    let default_tokens = builtin::find_builtin("default")
        .map(|m| m.tokens)
        .unwrap_or_else(|| resolved_skin.tokens.clone());

    let custom_filename = s.wallpaper_custom_path.as_deref().and_then(|p| {
        Path::new(p)
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned)
    });

    let preset = resolved_skin
        .wallpaper_preset
        .clone()
        .unwrap_or_else(|| resolved_skin.skin_id.clone());

    // When disabled, return a tiny payload immediately — NEVER read or base64-encode
    // a up-to-32 MiB custom image while Live Wallpaper is off.
    if !s.wallpaper_enabled {
        update_asset_scope(app, &manager, None);
        return build_disabled_state(
            s,
            resolved_skin.skin_id,
            resolved_skin.name,
            preset,
            custom_filename,
            if s.wallpaper_mode == "skin" {
                resolved_skin.tokens
            } else {
                default_tokens
            },
        );
    }

    let (power_state, playback_error) = {
        let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.last_power_state.clone(), g.last_error.clone())
    };

    let mut source_kind = "css".to_string();
    let mut media_path: Option<String> = None;
    let mut image_data_url: Option<String> = None;

    if s.wallpaper_mode == "custom" {
        if let Some(ref custom) = s.wallpaper_custom_path {
            if let Some(ext) = wallpaper_media_ext(custom) {
                let p = Path::new(custom);
                if p.is_file() {
                    if is_wallpaper_video_ext(ext) {
                        source_kind = "video".into();
                        media_path = Some(custom.clone());
                    } else if let Some(data_url) = read_image_data_url_bounded(p, ext) {
                        source_kind = "image".into();
                        image_data_url = Some(data_url);
                    }
                }
            }
        }
    } else if resolved_skin.wallpaper_kind.as_deref() == Some("video") {
        if let Some(ref mp) = resolved_skin.wallpaper_media_path {
            source_kind = "video".into();
            media_path = Some(mp.clone());
        }
    } else if resolved_skin.wallpaper_kind.as_deref() == Some("image") {
        if let Some(ref data_url) = resolved_skin.wallpaper_data_url {
            source_kind = "image".into();
            image_data_url = Some(data_url.clone());
        }
    }

    // Grant narrow asset-protocol scope ONLY when enabled and playing a video file.
    update_asset_scope(app, &manager, media_path.as_deref().map(PathBuf::from));

    WallpaperState {
        enabled: s.wallpaper_enabled,
        mode: s.wallpaper_mode.clone(),
        fit: s.wallpaper_fit.clone(),
        dim: clamp_wallpaper_dim(s.wallpaper_dim),
        muted: s.wallpaper_muted,
        monitor: s.wallpaper_monitor.clone(),
        pause_fullscreen: s.wallpaper_pause_fullscreen,
        pause_maximized: s.wallpaper_pause_maximized,
        pause_battery: s.wallpaper_pause_battery,
        power_state,
        source_kind,
        skin_id: resolved_skin.skin_id,
        skin_name: resolved_skin.name,
        preset,
        custom_path: s.wallpaper_custom_path.clone(),
        custom_filename,
        media_path,
        image_data_url,
        playback_error,
        tokens: if s.wallpaper_mode == "skin" {
            resolved_skin.tokens
        } else {
            default_tokens
        },
    }
}

// Independent owners prevent one closing surface from resuming under another.
pub fn set_interaction_pause(app: &AppHandle, owner: &str, open: bool) {
    let Some(manager) = app.try_state::<WallpaperManager>() else { return };
    let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
    g.interaction(owner, open, Instant::now());
}

impl Inner {
    fn interaction(&mut self, owner: &str, open: bool, now: Instant) {
        let bit = match owner { "notch" => 1, "dock" => 2, _ => return };
        let before = self.interactions;
        if open { self.interactions |= bit; } else { self.interactions &= !bit; }
        if before == self.interactions { return; }
        self.resume_after = (self.interactions == 0).then(|| now + Duration::from_millis(400));
        if let Some(h) = &self.watcher_thread { h.thread().unpark(); }
    }
}

#[test]
fn overlapping_interactions_hold_until_last_close() {
    let mut g = Inner::default();
    let now = Instant::now();
    g.interaction("dock", true, now);
    g.interaction("notch", true, now);
    g.interaction("dock", false, now);
    assert_ne!(g.interactions, 0);
    assert!(g.resume_after.is_none());
    g.interaction("notch", false, now);
    assert_eq!(g.resume_after, Some(now + Duration::from_millis(400)));
    g.interaction("dock", true, now);
    assert!(g.resume_after.is_none());
    g.interaction("start-drawer", true, now);
    g.interaction("dock", false, now);
    assert_eq!(g.interactions, 0);
}

fn ensure_watcher(app: &AppHandle) {
    let manager = app.state::<WallpaperManager>();
    let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
    if g.watcher_thread.is_some() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let app_handle = app.clone();
    match thread::Builder::new()
        .name("wallpaper-power-watcher".into())
        .spawn(move || {
            while !stop_flag.load(Ordering::Acquire) {
                poll_power_once(&app_handle);
                let manager = app_handle.state::<WallpaperManager>();
                let deadline = manager.inner.lock().unwrap_or_else(|e| e.into_inner()).resume_after;
                let wait = deadline.map_or(Duration::from_millis(750), |d| d.saturating_duration_since(Instant::now()));
                thread::park_timeout(wait);
            }
        }) {
        Ok(handle) => {
            g.watcher_stop = Some(stop);
            g.watcher_thread = Some(handle);
        }
        Err(e) => {
            eprintln!("[wallpaper] start power watcher failed: {e}");
        }
    }
}

fn stop_watcher(manager: &WallpaperManager) {
    let (stop, handle) = {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.watcher_stop.take(), g.watcher_thread.take())
    };
    if let Some(flag) = stop {
        flag.store(true, Ordering::Release);
    }
    if let Some(h) = handle {
        h.thread().unpark();
        let _ = h.join();
    }
}

fn poll_power_once(app: &AppHandle) {
    let Some(store) = app.try_state::<Store>() else {
        return;
    };
    let s = store
        .current
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if !s.wallpaper_enabled {
        return;
    }
    let Some(manager) = app.try_state::<WallpaperManager>() else {
        return;
    };
    let rect = {
        let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.monitor_rect
    };

    #[cfg(windows)]
    let (is_fullscreen, is_maximized) =
        crate::platform::windows::wallpaper_host::wallpaper_occlusion(rect);
    #[cfg(not(windows))]
    let (is_fullscreen, is_maximized) = {
        let _ = rect;
        (false, false)
    };

    #[cfg(windows)]
    let on_battery = crate::platform::windows::wallpaper_host::is_on_battery();
    #[cfg(not(windows))]
    let on_battery = false;

    let (next, changed, suspend) = {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = evaluate_pause_policy(PausePolicyInput {
            manual_paused: g.manual_paused,
            pause_fullscreen: s.wallpaper_pause_fullscreen,
            pause_maximized: s.wallpaper_pause_maximized,
            pause_battery: s.wallpaper_pause_battery,
            is_fullscreen,
            is_maximized,
            on_battery,
        });
        let now = Instant::now();
        g.resume_after = g.resume_after.filter(|d| *d > now);
        if !next.paused && (g.interactions != 0 || g.resume_after.is_some()) {
            next = WallpaperPowerState { paused: true, reason: "interaction".into() };
        }
        let changed = g.last_power_state != next;
        if changed {
            g.last_power_state = next.clone();
            g.suspend_requested = false;
        }
        let suspend = if next.paused {
            now.duration_since(*g.paused_since.get_or_insert(now)) >= Duration::from_secs(10)
                && !g.suspend_requested && g.active_hwnd != 0
        } else {
            g.paused_since = None;
            g.suspend_requested = false;
            false
        };
        g.suspend_requested |= suspend;
        (next, changed, suspend)
    };
    if changed || suspend {
        if let Some(win) = app.get_webview_window("wallpaper") {
            if changed { crate::studio::resume_webview(&win); }
            crate::studio::memory_target(&win, next.paused);
            if suspend {
                // Keep the last frame visible for partial coverage and manual pauses.
                #[cfg(windows)]
                if next.reason == "fullscreen" {
                    crate::platform::windows::health::hide_covered_wallpaper(&win);
                }
                crate::studio::suspend_webview(&win);
            }
        }
        if changed { let _ = app.emit("wallpaper:power_state", &next); }
    }
}

fn teardown(app: &AppHandle) {
    let Some(manager) = app.try_state::<WallpaperManager>() else {
        return;
    };
    stop_watcher(&manager);
    update_asset_scope(app, &manager, None);

    let hwnd = {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.last_power_state = WallpaperPowerState::default();
        g.manual_paused = false;
        g.paused_since = None;
        g.suspend_requested = false;
        g.last_attached_rect = None;
        g.last_error = None;
        std::mem::take(&mut g.active_hwnd)
    };

    #[cfg(windows)]
    if hwnd != 0 {
        crate::platform::windows::wallpaper_host::detach_and_repaint(hwnd);
    }
    #[cfg(not(windows))]
    let _ = hwnd;

    if let Some(win) = app.get_webview_window("wallpaper") {
        let _ = win.destroy();
    }
}

/// Reconciles live wallpaper state with current Settings.
/// Guarantees 0 MB RAM and 0% CPU (no WebView, no background thread) when disabled.
pub fn configure(app: &AppHandle, s: &Settings) {
    if !s.wallpaper_enabled {
        teardown(app);
        let state = build_state(app, s);
        let _ = app.emit("wallpaper:updated", &state);
        return;
    }

    let rect = resolve_monitor_rect(app, &s.wallpaper_monitor);
    let manager = app.state::<WallpaperManager>();
    let needs_spawn = {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.monitor_rect = rect;
        if app.get_webview_window("wallpaper").is_none() && !g.spawning {
            g.spawning = true;
            true
        } else {
            false
        }
    };

    ensure_watcher(app);

    if needs_spawn {
        let app_clone = app.clone();
        let _ = thread::Builder::new()
            .name("wallpaper-spawn".into())
            .spawn(move || {
                #[allow(unused_mut)]
                let mut builder = tauri::WebviewWindowBuilder::new(
                    &app_clone,
                    "wallpaper",
                    tauri::WebviewUrl::App("wallpaper.html".into()),
                )
                .title("")
                .decorations(false)
                .transparent(false)
                .background_color(tauri::window::Color(8, 10, 16, 255))
                .skip_taskbar(true)
                .focusable(false)
                .resizable(false)
                .shadow(false)
                .visible(false);
                #[cfg(windows)]
                {
                    builder = builder.additional_browser_args(crate::studio::WEBVIEW2_LOW_MEM_ARGS);
                }
                let res = builder.build();

                let mgr = app_clone.state::<WallpaperManager>();
                match res {
                    Ok(win) => {
                        let current_settings = app_clone
                            .state::<Store>()
                            .current
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        if !current_settings.wallpaper_enabled {
                            // User disabled while window was spawning; clean up immediately.
                            let _ = win.destroy();
                            mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).spawning = false;
                            return;
                        }
                        let cur_rect = mgr
                            .inner
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .monitor_rect;
                        #[cfg(windows)]
                        let _ = crate::platform::windows::window::configure_overlay_window(&win);
                        #[cfg(windows)]
                        if let Ok(raw_hwnd) = win.hwnd() {
                            let hwnd = raw_hwnd.0 as usize;
                            mgr.inner
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .active_hwnd = hwnd;
                            if let Err(e) =
                                crate::platform::windows::wallpaper_host::attach_to_desktop(
                                    hwnd,
                                    cur_rect[0],
                                    cur_rect[1],
                                    cur_rect[2].max(1) as u32,
                                    cur_rect[3].max(1) as u32,
                                )
                            {
                                eprintln!("[wallpaper] WorkerW attach failed: {e}");
                                let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                g.last_attached_rect = None;
                                g.last_error = Some(e);
                            } else {
                                let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                g.last_attached_rect = Some(cur_rect);
                                g.last_error = None;
                            }
                        }
                        #[cfg(not(windows))]
                        let _ = cur_rect;
                        mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).spawning = false;
                        let st = build_state(&app_clone, &current_settings);
                        let _ = app_clone.emit("wallpaper:updated", &st);
                    }
                    Err(e) => {
                        eprintln!("[wallpaper] create window failed: {e}");
                        mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).spawning = false;
                    }
                }
            });
    } else {
        {
            let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.last_error = None;
        }
        #[cfg(windows)]
        {
            let (hwnd, needs_attach) = {
                let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
                (g.active_hwnd, g.last_attached_rect != Some(rect))
            };
            if hwnd != 0 && needs_attach {
                match crate::platform::windows::wallpaper_host::attach_to_desktop(
                    hwnd,
                    rect[0],
                    rect[1],
                    rect[2].max(1) as u32,
                    rect[3].max(1) as u32,
                ) {
                    Ok(()) => {
                        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.last_attached_rect = Some(rect);
                        g.last_error = None;
                    }
                    Err(e) => {
                        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.last_attached_rect = None;
                        g.last_error = Some(e);
                    }
                }
            }
        }
        let state = build_state(app, s);
        let _ = app.emit("wallpaper:updated", &state);
    }
}

pub fn stop(app: &AppHandle) {
    teardown(app);
}

struct PickerGuard;
impl PickerGuard {
    fn enter() -> Result<Self, String> {
        PICKER_BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| "A wallpaper media picker is already open.".into())
    }
}
impl Drop for PickerGuard {
    fn drop(&mut self) {
        PICKER_BUSY.store(false, Ordering::Release);
    }
}

#[tauri::command]
pub fn wallpaper_state(app: AppHandle, window: WebviewWindow) -> Result<WallpaperState, String> {
    if !matches!(window.label(), "settings" | "wallpaper") {
        return Err("Wallpaper or Settings window required.".into());
    }
    let s = app
        .state::<Store>()
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .clone();
    Ok(build_state(&app, &s))
}

#[tauri::command]
pub async fn wallpaper_pick_media(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<Settings>, String> {
    settings_only(&window)?;
    let _guard = PickerGuard::enter()?;
    let chosen = preferences::on_main(&app, move |_| dialog::pick_wallpaper_media(&window))?;
    let Some(path) = chosen else {
        return Ok(None);
    };
    let validated = tauri::async_runtime::spawn_blocking(move || validate_custom_media_file(&path))
        .await
        .map_err(|e| e.to_string())??;

    let updated = preferences::change(
        &app,
        move |s| {
            let mut n = s.clone();
            n.wallpaper_custom_path = Some(validated);
            n.wallpaper_mode = "custom".into();
            Ok(n)
        },
        None,
    )?;
    Ok(Some(updated))
}

#[tauri::command]
pub fn wallpaper_clear_media(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    preferences::change(
        &app,
        |s| {
            let mut n = s.clone();
            n.wallpaper_custom_path = None;
            n.wallpaper_mode = "skin".into();
            Ok(n)
        },
        None,
    )
}

#[tauri::command]
pub fn wallpaper_set_paused(
    app: AppHandle,
    window: WebviewWindow,
    paused: bool,
) -> Result<WallpaperPowerState, String> {
    settings_only(&window)?;
    let manager = app.state::<WallpaperManager>();
    manager.inner.lock().unwrap_or_else(|e| e.into_inner()).manual_paused = paused;
    poll_power_once(&app);
    let state = manager.inner.lock().unwrap_or_else(|e| e.into_inner()).last_power_state.clone();
    Ok(state)
}

#[tauri::command]
pub fn wallpaper_report_error(
    app: AppHandle,
    window: WebviewWindow,
    error: Option<String>,
) -> Result<(), String> {
    if window.label() != "wallpaper" {
        return Err("Wallpaper window required.".into());
    }
    let cleaned = error
        .map(|s| s.trim().chars().take(240).collect::<String>())
        .filter(|s| !s.is_empty());
    let manager = app.state::<WallpaperManager>();
    {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.last_error = cleaned.clone();
    }
    let _ = app.emit_to("settings", "wallpaper:error", &cleaned);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wallpaper_settings_defaults_clamping_and_lenient_deserialization() {
        let def = Settings::default();
        assert!(!def.wallpaper_enabled);
        assert_eq!(def.wallpaper_mode, "skin");
        assert!(def.wallpaper_custom_path.is_none());
        assert_eq!(def.wallpaper_fit, "cover");
        assert!(def.wallpaper_pause_fullscreen);
        assert!(def.wallpaper_pause_maximized);
        assert!(def.wallpaper_pause_battery);
        assert_eq!(def.wallpaper_dim, 0.0);
        assert!(def.wallpaper_muted);
        assert_eq!(def.wallpaper_monitor, "primary");

        // Clamping dim 0.0..=0.6
        let hi = def.patch(json!({ "wallpaper_dim": 1.5 })).unwrap();
        assert!((hi.wallpaper_dim - 0.6).abs() < 1e-6);
        let lo = def.patch(json!({ "wallpaper_dim": -0.4 })).unwrap();
        assert!((lo.wallpaper_dim - 0.0).abs() < 1e-6);

        // Lenient deserialization on invalid enum / types falls back to defaults
        let bad = serde_json::from_value::<Settings>(json!({
            "wallpaper_enabled": "yes",
            "wallpaper_mode": "invalid_mode",
            "wallpaper_fit": "stretch_bad",
            "wallpaper_dim": "not_a_number",
            "wallpaper_pause_fullscreen": 123,
            "wallpaper_monitor": ""
        }))
        .unwrap()
        .normalize();
        assert!(!bad.wallpaper_enabled);
        assert_eq!(bad.wallpaper_mode, "skin");
        assert_eq!(bad.wallpaper_fit, "cover");
        assert_eq!(bad.wallpaper_dim, 0.0);
        assert!(bad.wallpaper_pause_fullscreen);
        assert_eq!(bad.wallpaper_monitor, "primary");
    }

    #[test]
    fn wallpaper_path_validation_blocks_traversal_urls_and_bad_extensions() {
        // Valid local video & image paths
        for ok in [
            r"C:\Wallpapers\horizon.mp4",
            "D:/Media/loop.WEBM",
            r"E:\Art\cyber.webp",
            "D:/Pics/scene.png",
            "D:/Pics/photo.jpg",
            "D:/Pics/anim.gif",
        ] {
            assert!(valid_wallpaper_path(ok), "expected valid: {ok}");
        }

        // Rejected paths
        for bad in [
            "https://example.com/bg.mp4",
            r"\\server\share\bg.mp4",
            "D:/wallpapers/../secret.mp4",
            "relative/bg.mp4",
            "C:/bg.exe",
            "C:/bg.html",
            "C:/bg.svg",
            "C:/bg.txt:stream.mp4",
            "D:/null\0byte.png",
        ] {
            assert!(!valid_wallpaper_path(bad), "expected rejected: {bad}");
        }

        // Cannot patch wallpaper_custom_path directly via JSON settings_patch
        let def = Settings::default();
        assert!(def
            .patch(json!({ "wallpaper_custom_path": r"C:\Wallpapers\horizon.mp4" }))
            .is_err());
    }

    #[test]
    fn pause_policy_evaluates_priority_order() {
        // Active when nothing triggers
        let active = evaluate_pause_policy(PausePolicyInput {
            manual_paused: false,
            pause_fullscreen: true,
            pause_maximized: true,
            pause_battery: true,
            is_fullscreen: false,
            is_maximized: false,
            on_battery: false,
        });
        assert!(!active.paused);
        assert_eq!(active.reason, "active");

        // Battery pauses when enabled
        let batt = evaluate_pause_policy(PausePolicyInput {
            pause_battery: true,
            on_battery: true,
            ..Default::default()
        });
        assert!(batt.paused);
        assert_eq!(batt.reason, "battery");

        // Battery ignored when toggle off
        let batt_off = evaluate_pause_policy(PausePolicyInput {
            pause_battery: false,
            on_battery: true,
            ..Default::default()
        });
        assert!(!batt_off.paused);
        assert_eq!(batt_off.reason, "active");

        // Maximized pauses
        let max = evaluate_pause_policy(PausePolicyInput {
            pause_maximized: true,
            is_maximized: true,
            pause_battery: true,
            on_battery: true,
            ..Default::default()
        });
        assert!(max.paused);
        assert_eq!(max.reason, "maximized");

        // Fullscreen takes priority over maximized & battery
        let full = evaluate_pause_policy(PausePolicyInput {
            pause_fullscreen: true,
            is_fullscreen: true,
            pause_maximized: true,
            is_maximized: true,
            pause_battery: true,
            on_battery: true,
            ..Default::default()
        });
        assert!(full.paused);
        assert_eq!(full.reason, "fullscreen");

        // Manual pause takes highest priority
        let man = evaluate_pause_policy(PausePolicyInput {
            manual_paused: true,
            pause_fullscreen: true,
            is_fullscreen: true,
            ..Default::default()
        });
        assert!(man.paused);
        assert_eq!(man.reason, "manual");
    }

    #[test]
    fn wallpaper_patch_allows_unchanged_custom_path_and_mode_switches_but_rejects_untrusted_changes() {
        let picked = Settings {
            wallpaper_mode: "custom".into(),
            wallpaper_custom_path: Some(r"D:\Wallpapers\loop.mp4".into()),
            ..Settings::default()
        };

        // Switching mode / fit / dim / auto-pause without touching wallpaper_custom_path succeeds
        let to_skin = picked
            .patch(json!({
                "wallpaper_mode": "skin",
                "wallpaper_fit": "contain",
                "wallpaper_dim": 0.25,
                "wallpaper_pause_battery": false
            }))
            .expect("mode/fit/dim patch must succeed after pick");
        assert_eq!(to_skin.wallpaper_mode, "skin");
        assert_eq!(to_skin.wallpaper_fit, "contain");
        assert!((to_skin.wallpaper_dim - 0.25).abs() < 1e-6);
        assert!(!to_skin.wallpaper_pause_battery);
        assert_eq!(
            to_skin.wallpaper_custom_path.as_deref(),
            Some(r"D:\Wallpapers\loop.mp4")
        );

        // Sending the already-stored unchanged wallpaper_custom_path also succeeds
        let unchanged = picked
            .patch(json!({
                "wallpaper_custom_path": r"D:\Wallpapers\loop.mp4",
                "wallpaper_mode": "skin"
            }))
            .expect("unchanged wallpaper_custom_path must not trip picker guard");
        assert_eq!(unchanged.wallpaper_mode, "skin");
        assert_eq!(
            unchanged.wallpaper_custom_path.as_deref(),
            Some(r"D:\Wallpapers\loop.mp4")
        );

        // Attempting to change or clear wallpaper_custom_path via JSON patch is still rejected
        let err_replace = picked
            .patch(json!({ "wallpaper_custom_path": r"D:\Wallpapers\other.mp4" }))
            .unwrap_err();
        assert!(err_replace.contains("Use the local media picker"));
        let err_clear = picked
            .patch(json!({ "wallpaper_custom_path": null }))
            .unwrap_err();
        assert!(err_clear.contains("Use the local media picker"));
    }

    #[test]
    fn wallpaper_disabled_returns_tiny_zero_read_payload() {
        let tmp = tempfile::tempdir().unwrap();
        let img_path = tmp.path().join("huge.png");
        fs::write(&img_path, vec![0x89u8; 4096]).unwrap();
        let s = Settings {
            wallpaper_enabled: false,
            wallpaper_mode: "custom".into(),
            wallpaper_custom_path: Some(img_path.to_string_lossy().into_owned()),
            ..Settings::default()
        };
        let tokens = builtin::find_builtin("default").unwrap().tokens;
        let disabled = build_disabled_state(
            &s,
            "default".into(),
            "Obsidian Studio".into(),
            "default".into(),
            Some("huge.png".into()),
            tokens,
        );
        assert!(!disabled.enabled);
        assert_eq!(disabled.source_kind, "css");
        assert!(disabled.media_path.is_none());
        assert!(disabled.image_data_url.is_none());
        assert_eq!(disabled.custom_filename.as_deref(), Some("huge.png"));
    }
}
