//! Zero-cloud Phone Bridge runtime, 3-tier failover coordinator, and Tauri commands.
//! Spawns ZERO background threads or sockets when unpaired or disabled.

pub mod pairing;
pub mod protocol;
pub mod qr;
pub mod transport;

use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use pairing::{build_qr_svg, PairedDevice, PairingConfig};
use protocol::{
    authenticate_incoming, read_frame, write_json_frame, BridgeMessage, GalleryThumb,
    PhoneClipboardItem, PhoneNotification, TransportKind, WireFrame,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    net::{TcpListener, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, Condvar, Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use transport::{
    backoff_duration, discovery_reply_json, try_connect_failover, ConnectionState, SystemConnector,
    DISCONNECTED_MESSAGE, DISCOVERY_PROBE,
};

const MAX_NOTIFICATIONS: usize = 30;
const MAX_GALLERY_ITEMS: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhoneBridgeSnapshot {
    pub enabled: bool,
    pub connection: ConnectionState,
    pub paired: Option<PairedDevice>,
    pub notifications: Vec<PhoneNotification>,
    pub gallery: Vec<GalleryThumb>,
    pub last_clipboard: Option<PhoneClipboardItem>,
    pub qr_svg: String,
    pub manual_code: String,
    pub pc_name: String,
    pub port: u16,
    pub adb_port: u16,
}

#[derive(Debug)]
struct InnerState {
    config: PairingConfig,
    config_path: PathBuf,
    gallery_dir: PathBuf,
    pc_name: String,
    connection: ConnectionState,
    notifications: Vec<PhoneNotification>,
    gallery: Vec<GalleryThumb>,
    last_clipboard: Option<PhoneClipboardItem>,
    qr_svg: String,
    manual_code: String,
    outbound_tx: Option<Sender<BridgeMessage>>,
    worker_generation: u64,
    worker_running: bool,
    pairing_listening: bool,
}

pub struct PhoneBridge {
    inner: Arc<Mutex<InnerState>>,
    wake: Arc<Condvar>,
    shutdown: Arc<AtomicBool>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn host_pc_name() -> String {
    #[cfg(windows)]
    {
        crate::platform::windows::net::pc_name()
    }
    #[cfg(not(windows))]
    {
        "Desktop PC".into()
    }
}

fn host_ips() -> Vec<String> {
    #[cfg(windows)]
    {
        crate::platform::windows::net::local_ipv4_addresses()
    }
    #[cfg(not(windows))]
    {
        vec![]
    }
}

fn host_bt_mac() -> Option<String> {
    #[cfg(windows)]
    {
        crate::platform::windows::bluetooth::local_bluetooth_mac()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

fn refresh_qr(cfg: &PairingConfig, pc_name: &str) -> (String, String) {
    let payload = cfg.qr_payload(pc_name.to_string(), host_ips(), host_bt_mac());
    let svg = build_qr_svg(&payload).unwrap_or_default();
    let manual = cfg.manual_code(&payload);
    (svg, manual)
}

fn sanitize_filename(name: &str, mime: &str) -> String {
    let base: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(64)
        .collect();
    if !base.is_empty() && !base.starts_with('.') {
        return base;
    }
    let ext = match mime {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    };
    format!("phone_photo_{}.{ext}", unix_now())
}

impl InnerState {
    fn snapshot(&self, enabled: bool) -> PhoneBridgeSnapshot {
        PhoneBridgeSnapshot {
            enabled,
            connection: self.connection.clone(),
            paired: self.config.paired.clone(),
            notifications: self.notifications.clone(),
            gallery: self.gallery.clone(),
            last_clipboard: self.last_clipboard.clone(),
            qr_svg: self.qr_svg.clone(),
            manual_code: self.manual_code.clone(),
            pc_name: self.pc_name.clone(),
            port: self.config.port,
            adb_port: self.config.adb_port,
        }
    }

    /// Processes an authenticated protocol message from the connected phone.
    /// Returns optional side-effects to emit or stage on the PC.
    fn apply_incoming(
        &mut self,
        msg: BridgeMessage,
        transport: TransportKind,
        auto_clipboard: bool,
        notifications_enabled: bool,
    ) -> IncomingEffect {
        match msg {
            BridgeMessage::Heartbeat {
                phone_name,
                battery_pct,
                charging,
                transport: reported,
            } => {
                let clean_name: String = if phone_name.trim().is_empty() {
                    self.config
                        .paired
                        .as_ref()
                        .map(|p| p.phone_name.clone())
                        .unwrap_or_else(|| "Phone".into())
                } else {
                    phone_name.chars().take(64).collect()
                };
                self.connection = ConnectionState::Connected {
                    transport: reported,
                    phone_name: clean_name,
                    battery_pct: battery_pct.min(100),
                    charging,
                };
                IncomingEffect::Updated
            }
            BridgeMessage::ClipboardPush { text, timestamp } => {
                let trimmed = text.trim();
                if trimmed.is_empty() || text.len() > 262_144 {
                    return IncomingEffect::None;
                }
                let item = PhoneClipboardItem {
                    text: text.clone(),
                    timestamp: if timestamp == 0 { unix_now() } else { timestamp },
                };
                self.last_clipboard = Some(item.clone());
                IncomingEffect::Clipboard {
                    item,
                    auto_copy: auto_clipboard,
                }
            }
            BridgeMessage::NotificationPost {
                id,
                app,
                title,
                text,
                timestamp,
            } => {
                if id.trim().is_empty() {
                    return IncomingEffect::None;
                }
                let notif = PhoneNotification {
                    id: id.chars().take(96).collect(),
                    app: app.chars().take(64).collect(),
                    title: title.chars().take(160).collect(),
                    text: text.chars().take(400).collect(),
                    timestamp: if timestamp == 0 { unix_now() } else { timestamp },
                };
                self.notifications.retain(|n| n.id != notif.id);
                self.notifications.insert(0, notif.clone());
                self.notifications.truncate(MAX_NOTIFICATIONS);
                if notifications_enabled {
                    IncomingEffect::Notification(notif)
                } else {
                    IncomingEffect::Updated
                }
            }
            BridgeMessage::NotificationDismiss { id } => {
                let before = self.notifications.len();
                self.notifications.retain(|n| n.id != id);
                if self.notifications.len() != before {
                    IncomingEffect::Updated
                } else {
                    IncomingEffect::None
                }
            }
            BridgeMessage::GalleryListResponse { items } => {
                self.gallery = items.into_iter().take(MAX_GALLERY_ITEMS).collect();
                IncomingEffect::Updated
            }
            BridgeMessage::GalleryFetchResponse {
                name,
                mime,
                data_b64,
                ..
            } => match B64_STD.decode(data_b64.trim()) {
                Ok(bytes) if !bytes.is_empty() && bytes.len() <= 16 * 1024 * 1024 => {
                    let safe_name = sanitize_filename(&name, &mime);
                    IncomingEffect::SaveGalleryFile { safe_name, bytes }
                }
                _ => IncomingEffect::None,
            },
            BridgeMessage::Unpair => {
                self.config.paired = None;
                self.config.rotate_token();
                let _ = self.config.save_to(&self.config_path);
                let (svg, manual) = refresh_qr(&self.config, &self.pc_name);
                self.qr_svg = svg;
                self.manual_code = manual;
                self.connection = ConnectionState::Unpaired;
                self.notifications.clear();
                self.gallery.clear();
                self.outbound_tx = None;
                let _ = transport;
                IncomingEffect::Unpaired
            }
            _ => IncomingEffect::None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum IncomingEffect {
    None,
    Updated,
    Clipboard {
        item: PhoneClipboardItem,
        auto_copy: bool,
    },
    Notification(PhoneNotification),
    SaveGalleryFile {
        safe_name: String,
        bytes: Vec<u8>,
    },
    Unpaired,
}

impl PhoneBridge {
    pub fn load(config_dir: &Path) -> Self {
        let (config, config_path) = PairingConfig::load_or_create(config_dir);
        let pc_name = host_pc_name();
        let (qr_svg, manual_code) = refresh_qr(&config, &pc_name);
        let initial_conn = if config.paired.is_some() {
            ConnectionState::Disconnected {
                reason: DISCONNECTED_MESSAGE.into(),
                tried: Default::default(),
            }
        } else {
            ConnectionState::Unpaired
        };
        let gallery_dir = config_dir.join("phone_gallery");
        Self {
            inner: Arc::new(Mutex::new(InnerState {
                config,
                config_path,
                gallery_dir,
                pc_name,
                connection: initial_conn,
                notifications: Vec::new(),
                gallery: Vec::new(),
                last_clipboard: None,
                qr_svg,
                manual_code,
                outbound_tx: None,
                worker_generation: 0,
                worker_running: false,
                pairing_listening: false,
            })),
            wake: Arc::new(Condvar::new()),
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self, enabled: bool) -> PhoneBridgeSnapshot {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot(enabled)
    }

    fn stop_workers(&self) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.worker_generation = guard.worker_generation.wrapping_add(1);
        guard.worker_running = false;
        guard.pairing_listening = false;
        guard.outbound_tx = None;
        self.wake.notify_all();
    }

    fn ensure_worker(&self, app: &AppHandle, enabled: bool) {
        let (should_run, gen_id, port, pc_name, device_id, expected_token) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let active = enabled && (guard.config.paired.is_some() || guard.pairing_listening);
            if !active {
                guard.worker_generation = guard.worker_generation.wrapping_add(1);
                guard.worker_running = false;
                guard.outbound_tx = None;
                self.wake.notify_all();
                return;
            }
            if guard.worker_running {
                self.wake.notify_all();
                return;
            }
            guard.worker_generation = guard.worker_generation.wrapping_add(1);
            guard.worker_running = true;
            (
                true,
                guard.worker_generation,
                guard.config.port,
                guard.pc_name.clone(),
                guard.config.device_id.clone(),
                guard.config.token.clone(),
            )
        };
        if !should_run {
            return;
        }

        let inner = Arc::clone(&self.inner);
        let wake = Arc::clone(&self.wake);
        let shutdown = Arc::clone(&self.shutdown);
        let handle = app.clone();

        let _ = std::thread::Builder::new()
            .name("phone-bridge".into())
            .spawn(move || {
                run_bridge_worker(
                    handle,
                    inner,
                    wake,
                    shutdown,
                    gen_id,
                    port,
                    pc_name,
                    device_id,
                    expected_token,
                );
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn run_bridge_worker(
    app: AppHandle,
    inner: Arc<Mutex<InnerState>>,
    wake: Arc<Condvar>,
    shutdown: Arc<AtomicBool>,
    gen_id: u64,
    port: u16,
    pc_name: String,
    device_id: String,
    expected_token: String,
) {
    let tcp_listener = TcpListener::bind(("0.0.0.0", port)).ok();
    if let Some(ref l) = tcp_listener {
        let _ = l.set_nonblocking(true);
    }
    let udp_sock = UdpSocket::bind(("0.0.0.0", port)).ok();
    if let Some(ref u) = udp_sock {
        let _ = u.set_nonblocking(true);
    }

    let mut attempt: u32 = 0;

    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        let (cfg_snapshot, is_paired, pairing_listening) = {
            let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.worker_generation != gen_id {
                break;
            }
            (
                guard.config.clone(),
                guard.config.paired.is_some(),
                guard.pairing_listening,
            )
        };

        // Service any UDP LAN/hotspot discovery probes without blocking.
        if let Some(ref u) = udp_sock {
            let mut buf = [0u8; 128];
            if let Ok((n, peer)) = u.recv_from(&mut buf) {
                if &buf[..n] == DISCOVERY_PROBE {
                    let reply = discovery_reply_json(&pc_name, &device_id, port);
                    let _ = u.send_to(&reply, peer);
                }
            }
        }

        // Check for incoming TCP connection from phone (Wi-Fi / Hotspot / initial QR pair).
        if let Some(ref listener) = tcp_listener {
            if let Ok((mut stream, peer_addr)) = listener.accept() {
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
                if let Ok((phone_name, bt_mac)) =
                    authenticate_incoming(&mut stream, &expected_token, &pc_name)
                {
                    let peer_ip = peer_addr.ip().to_string();
                    {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        let paired = PairedDevice {
                            phone_name: phone_name.clone(),
                            phone_bt_mac: bt_mac.or_else(|| {
                                guard
                                    .config
                                    .paired
                                    .as_ref()
                                    .and_then(|p| p.phone_bt_mac.clone())
                            }),
                            last_ip: Some(peer_ip),
                            paired_at: unix_now(),
                        };
                        guard.config.paired = Some(paired);
                        guard.pairing_listening = false;
                        let _ = guard.config.save_to(&guard.config_path);
                        guard.connection = ConnectionState::Connected {
                            transport: TransportKind::Wifi,
                            phone_name,
                            battery_pct: 100,
                            charging: false,
                        };
                    }
                    emit_state(&app, &inner);
                    attempt = 0;
                    serve_connected_stream(
                        &app,
                        &inner,
                        &shutdown,
                        gen_id,
                        TransportKind::Wifi,
                        Box::new(stream),
                    );
                    continue;
                }
            }
        }

        // If paired, attempt active 3-tier outbound failover (Wi-Fi -> BT -> USB).
        if let Some(paired) = cfg_snapshot.paired.as_ref() {
            {
                let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.connection = ConnectionState::Connecting {
                    attempt: attempt.saturating_add(1),
                };
            }
            emit_state(&app, &inner);

            let connector = SystemConnector::new(pc_name.clone());
            match try_connect_failover(&connector, &cfg_snapshot, paired) {
                Ok((connected, _tried)) => {
                    {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        guard.connection = ConnectionState::Connected {
                            transport: connected.transport,
                            phone_name: paired.phone_name.clone(),
                            battery_pct: 100,
                            charging: false,
                        };
                    }
                    emit_state(&app, &inner);
                    attempt = 0;
                    serve_connected_stream(
                        &app,
                        &inner,
                        &shutdown,
                        gen_id,
                        connected.transport,
                        connected.stream,
                    );
                    continue;
                }
                Err(tried) => {
                    {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.worker_generation != gen_id {
                            break;
                        }
                        guard.connection = ConnectionState::Disconnected {
                            reason: DISCONNECTED_MESSAGE.into(),
                            tried,
                        };
                    }
                    emit_state(&app, &inner);
                }
            }
        } else if !pairing_listening {
            break;
        }

        let wait = if is_paired {
            let d = backoff_duration(attempt);
            attempt = attempt.saturating_add(1);
            d
        } else {
            Duration::from_millis(250)
        };

        let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation != gen_id || shutdown.load(Ordering::Acquire) {
            break;
        }
        let _ = wake.wait_timeout(guard, wait);
    }

    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    if guard.worker_generation == gen_id {
        guard.worker_running = false;
        guard.outbound_tx = None;
    }
}

fn serve_connected_stream(
    app: &AppHandle,
    inner: &Arc<Mutex<InnerState>>,
    shutdown: &Arc<AtomicBool>,
    gen_id: u64,
    transport: TransportKind,
    mut stream: Box<dyn transport::BridgeStream>,
) {
    let (tx, rx) = mpsc::channel::<BridgeMessage>();
    {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.outbound_tx = Some(tx);
    }

    // Request initial recent gallery thumbnails upon connection.
    let _ = write_json_frame(
        &mut stream,
        &BridgeMessage::GalleryListRequest {
            limit: MAX_GALLERY_ITEMS as u8,
        },
    );

    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        {
            let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            if guard.worker_generation != gen_id {
                break;
            }
        }

        // Flush any queued PC -> Phone commands.
        while let Ok(out_msg) = rx.try_recv() {
            if write_json_frame(&mut stream, &out_msg).is_err() {
                break;
            }
        }

        match read_frame(&mut stream) {
            Ok(WireFrame::Json(msg)) => {
                let cfg = crate::shelf::config(app);
                let effect = {
                    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.apply_incoming(
                        msg,
                        transport,
                        cfg.phone_auto_clipboard,
                        cfg.phone_notifications_enabled,
                    )
                };
                handle_effect(app, inner, effect);
            }
            Ok(WireFrame::Binary { header, payload }) => {
                if header.get("type").and_then(|v| v.as_str()) == Some("gallery_file")
                    && !payload.is_empty()
                {
                    let name = header
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("photo.jpg");
                    let mime = header
                        .get("mime")
                        .and_then(|v| v.as_str())
                        .unwrap_or("image/jpeg");
                    let safe_name = sanitize_filename(name, mime);
                    handle_effect(
                        app,
                        inner,
                        IncomingEffect::SaveGalleryFile {
                            safe_name,
                            bytes: payload,
                        },
                    );
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue;
            }
            Err(_) => break,
        }
    }

    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    guard.outbound_tx = None;
}

fn handle_effect(app: &AppHandle, inner: &Arc<Mutex<InnerState>>, effect: IncomingEffect) {
    match effect {
        IncomingEffect::None => {}
        IncomingEffect::Updated | IncomingEffect::Unpaired => {
            emit_state(app, inner);
        }
        IncomingEffect::Clipboard { item, auto_copy } => {
            let mut copied = false;
            if auto_copy {
                #[cfg(windows)]
                {
                    copied = crate::platform::windows::transfer::copy(
                        &crate::clipboard::Content::Text(item.text.clone()),
                    )
                    .is_ok();
                }
            }
            let _ = app.emit(
                "phone:clipboard",
                serde_json::json!({
                    "text": item.text,
                    "timestamp": item.timestamp,
                    "auto_copied": copied,
                }),
            );
            emit_state(app, inner);
        }
        IncomingEffect::Notification(notif) => {
            let _ = app.emit("phone:notification", &notif);
            emit_state(app, inner);
        }
        IncomingEffect::SaveGalleryFile { safe_name, bytes } => {
            let dir = {
                inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .gallery_dir
                    .clone()
            };
            if fs::create_dir_all(&dir).is_ok() {
                let target = dir.join(safe_name);
                if fs::write(&target, &bytes).is_ok() {
                    let _ = crate::shelf::land(app, &[target], "phone", 0);
                }
            }
        }
    }
}

fn emit_state(app: &AppHandle, inner: &Arc<Mutex<InnerState>>) {
    let enabled = crate::shelf::config(app).phone_bridge_enabled;
    let snap = inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .snapshot(enabled);
    let _ = app.emit("phone:updated", &snap);
}

pub fn configure(app: &AppHandle, settings: &crate::settings::Settings) {
    if let Some(bridge) = app.try_state::<PhoneBridge>() {
        if !settings.phone_bridge_enabled {
            bridge.stop_workers();
        } else {
            bridge.ensure_worker(app, true);
        }
        emit_state(app, &bridge.inner);
    }
}

pub fn stop(app: &AppHandle) {
    if let Some(bridge) = app.try_state::<PhoneBridge>() {
        bridge.shutdown.store(true, Ordering::Release);
        bridge.stop_workers();
    }
}

fn check_window(window: &WebviewWindow) -> Result<(), String> {
    if matches!(window.label(), "notch" | "dock" | "settings") {
        Ok(())
    } else {
        Err("local shell or settings window required".into())
    }
}

#[tauri::command]
pub fn phone_bridge_state(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<PhoneBridgeSnapshot, String> {
    check_window(&window)?;
    let enabled = crate::shelf::config(&app).phone_bridge_enabled;
    let bridge = app.state::<PhoneBridge>();
    Ok(bridge.snapshot(enabled))
}

#[tauri::command]
pub fn phone_bridge_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    id: Option<String>,
    text: Option<String>,
) -> Result<PhoneBridgeSnapshot, String> {
    check_window(&window)?;
    let cfg = crate::shelf::config(&app);
    let bridge = app.state::<PhoneBridge>();
    let act = action.trim().to_ascii_lowercase();

    match act.as_str() {
        "snapshot" | "get" => {}
        "begin_pairing" => {
            if cfg.phone_bridge_enabled {
                {
                    let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.config.paired.is_none() {
                        let (svg, manual) = refresh_qr(&guard.config, &guard.pc_name);
                        guard.qr_svg = svg;
                        guard.manual_code = manual;
                        guard.pairing_listening = true;
                    }
                }
                bridge.ensure_worker(&app, true);
            }
        }
        "stop_pairing" => {
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.pairing_listening = false;
            if guard.config.paired.is_none() {
                guard.worker_generation = guard.worker_generation.wrapping_add(1);
                guard.worker_running = false;
                bridge.wake.notify_all();
            }
        }
        "reconnect" => {
            if !cfg.phone_bridge_enabled {
                return Err("Phone Bridge is disabled in Settings".into());
            }
            bridge.ensure_worker(&app, true);
            bridge.wake.notify_all();
        }
        "unpair" => {
            {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(tx) = guard.outbound_tx.as_ref() {
                    let _ = tx.send(BridgeMessage::Unpair);
                }
                guard.config.paired = None;
                guard.config.rotate_token();
                let _ = guard.config.save_to(&guard.config_path);
                let (svg, manual) = refresh_qr(&guard.config, &guard.pc_name);
                guard.qr_svg = svg;
                guard.manual_code = manual;
                guard.connection = ConnectionState::Unpaired;
                guard.notifications.clear();
                guard.gallery.clear();
                guard.last_clipboard = None;
            }
            bridge.stop_workers();
        }
        "regenerate_pairing" => {
            {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.config.rotate_token();
                let _ = guard.config.save_to(&guard.config_path);
                let (svg, manual) = refresh_qr(&guard.config, &guard.pc_name);
                guard.qr_svg = svg;
                guard.manual_code = manual;
            }
            if cfg.phone_bridge_enabled {
                bridge.stop_workers();
                bridge.ensure_worker(&app, true);
            }
        }
        "send_clipboard" => {
            let clip_text = match text {
                Some(t) if !t.trim().is_empty() => t,
                _ => {
                    #[cfg(windows)]
                    {
                        crate::platform::windows::transfer::read_text()
                            .ok_or_else(|| "PC clipboard has no text to send".to_string())?
                    }
                    #[cfg(not(windows))]
                    {
                        return Err("Clipboard read requires Windows".into());
                    }
                }
            };
            let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            let tx = guard
                .outbound_tx
                .as_ref()
                .ok_or_else(|| "Phone is not connected".to_string())?;
            tx.send(BridgeMessage::ClipboardPush {
                text: clip_text,
                timestamp: unix_now(),
            })
            .map_err(|_| "Failed to queue clipboard message".to_string())?;
        }
        "copy_phone_clipboard" => {
            let latest = {
                bridge
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .last_clipboard
                    .as_ref()
                    .map(|c| c.text.clone())
            }
            .ok_or_else(|| "No phone clipboard item available".to_string())?;
            #[cfg(windows)]
            {
                crate::platform::windows::transfer::copy(&crate::clipboard::Content::Text(latest))?;
            }
            #[cfg(not(windows))]
            {
                let _ = latest;
            }
        }
        "dismiss_notification" => {
            let target_id = id.ok_or_else(|| "Notification id required".to_string())?;
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.notifications.retain(|n| n.id != target_id);
            if let Some(tx) = guard.outbound_tx.as_ref() {
                let _ = tx.send(BridgeMessage::NotificationDismiss { id: target_id });
            }
        }
        "refresh_gallery" => {
            let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(tx) = guard.outbound_tx.as_ref() {
                let _ = tx.send(BridgeMessage::GalleryListRequest {
                    limit: MAX_GALLERY_ITEMS as u8,
                });
            }
        }
        "save_to_shelf" => {
            let target_id = id.ok_or_else(|| "Photo id required".to_string())?;
            let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            let tx = guard
                .outbound_tx
                .as_ref()
                .ok_or_else(|| "Phone is not connected".to_string())?;
            tx.send(BridgeMessage::GalleryFetchRequest { id: target_id })
                .map_err(|_| "Failed to request photo".to_string())?;
        }
        _ => return Err(format!("Unsupported phone_bridge action: {action}")),
    }

    let snap = bridge.snapshot(cfg.phone_bridge_enabled);
    let _ = app.emit("phone:updated", &snap);
    Ok(snap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use transport::{BridgeStream, TransportConnector};

    struct DuplexMock {
        read_buf: Cursor<Vec<u8>>,
        written: Vec<u8>,
    }

    impl DuplexMock {
        fn new(incoming: Vec<u8>) -> Self {
            Self {
                read_buf: Cursor::new(incoming),
                written: Vec::new(),
            }
        }
    }

    impl std::io::Read for DuplexMock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.read_buf.read(buf)
        }
    }

    impl std::io::Write for DuplexMock {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct MockConnector {
        wifi_ok: bool,
        bt_ok: bool,
        usb_ok: bool,
    }

    impl TransportConnector for MockConnector {
        fn try_wifi(&self, _: &PairingConfig, _: &PairedDevice) -> Result<Box<dyn BridgeStream>, String> {
            if self.wifi_ok {
                Ok(Box::new(DuplexMock::new(vec![])))
            } else {
                Err("Wi-Fi off".into())
            }
        }
        fn try_bluetooth(&self, _: &PairingConfig, _: &PairedDevice) -> Result<Box<dyn BridgeStream>, String> {
            if self.bt_ok {
                Ok(Box::new(DuplexMock::new(vec![])))
            } else {
                Err("BT off".into())
            }
        }
        fn try_usb(&self, _: &PairingConfig, _: &PairedDevice) -> Result<Box<dyn BridgeStream>, String> {
            if self.usb_ok {
                Ok(Box::new(DuplexMock::new(vec![])))
            } else {
                Err("No USB cable".into())
            }
        }
    }

    #[test]
    fn framing_json_and_binary_roundtrip() {
        let mut buf = Vec::new();
        let msg = BridgeMessage::Heartbeat {
            phone_name: "Pixel 9".into(),
            battery_pct: 84,
            charging: true,
            transport: TransportKind::Wifi,
        };
        protocol::write_json_frame(&mut buf, &msg).unwrap();
        let decoded = protocol::read_frame(&mut Cursor::new(buf)).unwrap();
        assert_eq!(decoded, WireFrame::Json(msg));

        let mut bin_buf = Vec::new();
        let hdr = serde_json::json!({"type": "gallery_file", "id": "p1", "name": "a.jpg", "mime": "image/jpeg"});
        let raw = vec![0xff, 0xd8, 0xff, 0xd9];
        protocol::write_binary_frame(&mut bin_buf, &hdr, &raw).unwrap();
        let decoded_bin = protocol::read_frame(&mut Cursor::new(bin_buf)).unwrap();
        assert_eq!(
            decoded_bin,
            WireFrame::Binary {
                header: hdr,
                payload: raw
            }
        );
    }

    #[test]
    fn token_auth_accepts_valid_and_rejects_invalid() {
        let mut valid_in = Vec::new();
        protocol::write_json_frame(
            &mut valid_in,
            &BridgeMessage::Auth {
                token: "super-secret-256-bit-token-value-123456".into(),
                device_name: "Galaxy S24".into(),
                bt_mac: Some("AA:BB:CC:DD:EE:FF".into()),
                protocol_version: protocol::PROTOCOL_VERSION,
            },
        )
        .unwrap();
        let mut mock = DuplexMock::new(valid_in);
        let (name, mac) =
            authenticate_incoming(&mut mock, "super-secret-256-bit-token-value-123456", "MyPC")
                .unwrap();
        assert_eq!(name, "Galaxy S24");
        assert_eq!(mac.as_deref(), Some("AA:BB:CC:DD:EE:FF"));
        let reply = protocol::read_frame(&mut Cursor::new(mock.written)).unwrap();
        assert!(matches!(reply, WireFrame::Json(BridgeMessage::AuthOk { .. })));

        let mut bad_in = Vec::new();
        protocol::write_json_frame(
            &mut bad_in,
            &BridgeMessage::Auth {
                token: "wrong-token".into(),
                device_name: "Attacker".into(),
                bt_mac: None,
                protocol_version: protocol::PROTOCOL_VERSION,
            },
        )
        .unwrap();
        let mut mock_bad = DuplexMock::new(bad_in);
        assert!(
            authenticate_incoming(&mut mock_bad, "super-secret-256-bit-token-value-123456", "MyPC")
                .is_err()
        );
        let reply_bad = protocol::read_frame(&mut Cursor::new(mock_bad.written)).unwrap();
        assert!(matches!(
            reply_bad,
            WireFrame::Json(BridgeMessage::AuthError { .. })
        ));
    }

    #[test]
    fn qr_payload_and_offline_svg_generation() {
        let cfg = PairingConfig::fresh();
        assert!(cfg.token.len() >= 40);
        let payload = cfg.qr_payload(
            "Studio-PC".into(),
            vec!["192.168.1.42".into(), "192.168.43.10".into()],
            Some("11:22:33:44:55:66".into()),
        );
        assert_eq!(payload.v, 1);
        assert_eq!(payload.ips.len(), 2);
        assert_eq!(payload.bt_uuid, pairing::STARTUP_SPP_UUID);

        let svg = build_qr_svg(&payload).unwrap();
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("viewBox="));
        assert!(svg.contains("<path "));
        let without_xmlns = svg.replace(r#"xmlns="http://www.w3.org/2000/svg""#, "");
        assert!(!without_xmlns.contains("http://"));
        assert!(!without_xmlns.contains("https://"));
    }

    #[test]
    fn three_tier_failover_priority_and_backoff() {
        let cfg = PairingConfig::fresh();
        let paired = PairedDevice {
            phone_name: "Test Phone".into(),
            phone_bt_mac: Some("AA:BB:CC:11:22:33".into()),
            last_ip: Some("192.168.1.99".into()),
            paired_at: 1,
        };

        // 1. Wi-Fi wins when available
        let c1 = MockConnector { wifi_ok: true, bt_ok: true, usb_ok: true };
        let (conn1, _) = try_connect_failover(&c1, &cfg, &paired).unwrap();
        assert_eq!(conn1.transport, TransportKind::Wifi);

        // 2. Wi-Fi fails -> Bluetooth wins
        let c2 = MockConnector { wifi_ok: false, bt_ok: true, usb_ok: true };
        let (conn2, tried2) = try_connect_failover(&c2, &cfg, &paired).unwrap();
        assert_eq!(conn2.transport, TransportKind::Bluetooth);
        assert_eq!(tried2.wifi, "Wi-Fi off");

        // 3. Wi-Fi + Bluetooth fail -> USB wins
        let c3 = MockConnector { wifi_ok: false, bt_ok: false, usb_ok: true };
        let (conn3, tried3) = try_connect_failover(&c3, &cfg, &paired).unwrap();
        assert_eq!(conn3.transport, TransportKind::Usb);
        assert_eq!(tried3.bluetooth, "BT off");

        // 4. All 3 fail -> Disconnected with all reasons
        let c4 = MockConnector { wifi_ok: false, bt_ok: false, usb_ok: false };
        let err = try_connect_failover(&c4, &cfg, &paired).err().unwrap();
        assert_eq!(err.wifi, "Wi-Fi off");
        assert_eq!(err.bluetooth, "BT off");
        assert_eq!(err.usb, "No USB cable");

        // Exponential backoff schedule: 3s -> 8s -> 15s cap
        assert_eq!(backoff_duration(0), Duration::from_secs(3));
        assert_eq!(backoff_duration(1), Duration::from_secs(8));
        assert_eq!(backoff_duration(2), Duration::from_secs(15));
        assert_eq!(backoff_duration(9), Duration::from_secs(15));
    }

    #[test]
    fn incoming_messages_update_notifications_clipboard_and_gallery() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let mut guard = bridge.inner.lock().unwrap();

        // Heartbeat
        let eff = guard.apply_incoming(
            BridgeMessage::Heartbeat {
                phone_name: "OnePlus 13".into(),
                battery_pct: 72,
                charging: false,
                transport: TransportKind::Bluetooth,
            },
            TransportKind::Bluetooth,
            false,
            true,
        );
        assert_eq!(eff, IncomingEffect::Updated);
        assert!(matches!(
            guard.connection,
            ConnectionState::Connected {
                transport: TransportKind::Bluetooth,
                battery_pct: 72,
                charging: false,
                ..
            }
        ));

        // Clipboard push
        let eff_clip = guard.apply_incoming(
            BridgeMessage::ClipboardPush {
                text: "https://example.local/note".into(),
                timestamp: 100,
            },
            TransportKind::Bluetooth,
            true,
            true,
        );
        assert!(matches!(
            eff_clip,
            IncomingEffect::Clipboard { auto_copy: true, .. }
        ));
        assert_eq!(
            guard.last_clipboard.as_ref().unwrap().text,
            "https://example.local/note"
        );

        // Notification post + dismiss
        let eff_notif = guard.apply_incoming(
            BridgeMessage::NotificationPost {
                id: "n1".into(),
                app: "Messages".into(),
                title: "Alex".into(),
                text: "See you at 6".into(),
                timestamp: 101,
            },
            TransportKind::Bluetooth,
            false,
            true,
        );
        assert!(matches!(eff_notif, IncomingEffect::Notification(_)));
        assert_eq!(guard.notifications.len(), 1);

        let eff_dis = guard.apply_incoming(
            BridgeMessage::NotificationDismiss { id: "n1".into() },
            TransportKind::Bluetooth,
            false,
            true,
        );
        assert_eq!(eff_dis, IncomingEffect::Updated);
        assert!(guard.notifications.is_empty());

        // Gallery list & fetch
        let eff_gal = guard.apply_incoming(
            BridgeMessage::GalleryListResponse {
                items: vec![GalleryThumb {
                    id: "g1".into(),
                    name: "IMG_001.jpg".into(),
                    mime: "image/jpeg".into(),
                    width: 400,
                    height: 300,
                    timestamp: 102,
                    thumb_data_url: "data:image/jpeg;base64,/9j/".into(),
                }],
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert_eq!(eff_gal, IncomingEffect::Updated);
        assert_eq!(guard.gallery.len(), 1);

        let eff_fetch = guard.apply_incoming(
            BridgeMessage::GalleryFetchResponse {
                id: "g1".into(),
                name: "../IMG_001.jpg".into(),
                mime: "image/jpeg".into(),
                data_b64: B64_STD.encode(b"fake-jpeg-bytes"),
            },
            TransportKind::Wifi,
            false,
            true,
        );
        match eff_fetch {
            IncomingEffect::SaveGalleryFile { safe_name, bytes } => {
                assert!(!safe_name.contains(".."));
                assert_eq!(bytes, b"fake-jpeg-bytes");
            }
            _ => panic!("expected SaveGalleryFile effect"),
        }
    }
}
