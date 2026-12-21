//! Zero-cloud Phone Bridge runtime, 3-tier failover coordinator, and Tauri commands.
//! Spawns ZERO background threads or sockets when unpaired or disabled.

pub mod pairing;
pub mod protocol;
pub mod qr;
pub mod transport;

use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use pairing::{
    build_qr_svg, OtpAttemptOutcome, OtpChallenge, PairedDevice, PairingConfig,
    OTP_LOCKOUT_COOLDOWN_SECS, STARTUP_SPP_UUID,
};
use protocol::{
    handshake_incoming, sanitize_accent_hex, sanitize_icon_data_url, write_json_frame,
    BridgeMessage, FramePoll, FrameReader, GalleryThumb, IncomingHandshake, OtpGrant,
    PhoneClipboardEntry, PhoneClipboardItem, PhoneNotification, TransportKind, WireFrame,
    DEFAULT_GALLERY_LIMIT, MAX_CLIPBOARD_IMAGE_BYTES, MAX_PHONE_CLIPBOARD_ITEMS,
    MAX_PHONE_CLIPBOARD_RAM_BYTES,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{ErrorKind, Write},
    net::{TcpListener, UdpSocket},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use transport::{
    backoff_duration, discovery_reply_json, try_connect_failover, ConnectionState, SystemConnector,
    TransportReadiness, ACTIVE_READ_TIMEOUT, ACTIVE_WRITE_TIMEOUT, DISCONNECTED_MESSAGE,
    DISCOVERY_PROBE, LIVENESS_TIMEOUT, PING_INTERVAL,
};

const MAX_NOTIFICATIONS: usize = 30;
const MAX_GALLERY_TOTAL: usize = 200;
const MAX_CLIPBOARD_BYTES: usize = 262_144;
const MAX_GALLERY_FILE_BYTES: usize = 16 * 1024 * 1024;
const CLIPBOARD_ACK_TIMEOUT: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhoneBridgeSnapshot {
    pub enabled: bool,
    pub connection: ConnectionState,
    pub transports: TransportReadiness,
    pub bt_verified: bool,
    pub paired: Option<PairedDevice>,
    pub notifications: Vec<PhoneNotification>,
    pub gallery: Vec<GalleryThumb>,
    pub gallery_has_more: bool,
    pub last_clipboard: Option<PhoneClipboardItem>,
    pub phone_clipboard_history: Vec<PhoneClipboardEntry>,
    pub qr_svg: String,
    pub manual_code: String,
    pub otp: Option<OtpChallenge>,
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
    transports: TransportReadiness,
    bt_verified: bool,
    notifications: Vec<PhoneNotification>,
    gallery: Vec<GalleryThumb>,
    gallery_has_more: bool,
    last_clipboard: Option<PhoneClipboardItem>,
    phone_clipboard_history: Vec<PhoneClipboardEntry>,
    phone_clip_seq: u64,
    qr_svg: String,
    manual_code: String,
    active_otp: Option<OtpChallenge>,
    otp_cooldown_until: u64,
    outbound_tx: Option<Sender<BridgeMessage>>,
    clipboard_op_seq: u64,
    pending_clipboard_acks: HashMap<String, Sender<bool>>,
    pending_gallery_fetches: HashSet<(u64, String)>,
    worker_generation: u64,
    session_generation: u64,
    worker_running: bool,
    pairing_leases: HashSet<String>,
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

fn probe_transport_readiness(
    active: Option<TransportKind>,
    include_usb: bool,
) -> TransportReadiness {
    let wifi_ready = !host_ips().is_empty();
    #[cfg(windows)]
    let bt_ready = crate::platform::windows::bluetooth::bluetooth_radio_ready();
    #[cfg(not(windows))]
    let bt_ready = false;

    #[cfg(windows)]
    let usb_ready = if include_usb {
        crate::platform::windows::adb::is_usb_device_ready()
    } else {
        matches!(active, Some(TransportKind::Usb))
    };
    #[cfg(not(windows))]
    let usb_ready = {
        let _ = include_usb;
        false
    };

    TransportReadiness {
        wifi_ready: wifi_ready || matches!(active, Some(TransportKind::Wifi)),
        bt_ready: bt_ready || matches!(active, Some(TransportKind::Bluetooth)),
        usb_ready: usb_ready || matches!(active, Some(TransportKind::Usb)),
        active: active
            .map(|t| t.as_str().to_string())
            .unwrap_or_else(|| "none".into()),
    }
}

fn refresh_qr(cfg: &PairingConfig, pc_name: &str) -> (String, String) {
    let payload = cfg.qr_payload(pc_name.to_string(), host_ips(), host_bt_mac());
    let svg = build_qr_svg(&payload).unwrap_or_default();
    let manual = cfg.manual_code(&payload);
    (svg, manual)
}

/// Validates PNG/JPEG magic bytes for `clipboard_image` (cap <= 12 MiB), decodes dimensions
/// with strict allocation limits, and produces a compact JPEG data-URL thumbnail.
fn validate_clipboard_image(bytes: &[u8]) -> Option<(&'static str, u32, u32, String)> {
    if bytes.is_empty() || bytes.len() > MAX_CLIPBOARD_IMAGE_BYTES {
        return None;
    }
    let (mime, fmt) = if bytes.len() >= 8
        && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
    {
        ("image/png", image::ImageFormat::Png)
    } else if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        ("image/jpeg", image::ImageFormat::Jpeg)
    } else {
        return None;
    };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), fmt);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    let w = img.width();
    let h = img.height();
    let thumb = crate::clipboard::thumbnail(&img);
    Some((mime, w, h, thumb))
}

fn looks_sensitive_clip(t: &str) -> bool {
    let s = t.trim().to_ascii_lowercase();
    [
        "-----begin private key",
        "private key-----",
        "bearer ",
        "password=",
        "api_key=",
        "access_token=",
        "x-api-key:",
        "sk-",
        "ghp_",
        "github_pat_",
        "akia",
        "xoxb-",
        "eyj",
    ]
    .iter()
    .any(|v| s.contains(v) && s.len() >= 16)
}

/// Validates image magic bytes and returns `(validated_mime, canonical_ext)`.
/// Rejects non-image payloads and enforces the 16 MiB size cap.
fn validate_image_magic(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.is_empty() || bytes.len() > MAX_GALLERY_FILE_BYTES {
        return None;
    }
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(("image/png", "png"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return Some(("image/bmp", "bmp"));
    }
    None
}

/// Produces a safe local filename stem (no directories, no untrusted extension).
fn sanitize_stem(name: &str) -> String {
    let file_part = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(name);
    let stem_raw = match file_part.rfind('.') {
        Some(idx) if idx > 0 => &file_part[..idx],
        _ => file_part,
    };
    let clean: String = stem_raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(56)
        .collect();
    let upper = clean.to_ascii_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6"
            | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6"
            | "LPT7" | "LPT8" | "LPT9"
    );
    if clean.is_empty() || reserved {
        format!("phone_photo_{}", unix_now())
    } else {
        clean
    }
}

/// Atomically writes `bytes` into `dir` using a temp file + `persist_noclobber` with
/// sequential suffixing (`stem.ext`, `stem (1).ext`, ...) so existing files are never overwritten.
fn write_gallery_noclobber(
    dir: &Path,
    raw_name: &str,
    ext: &str,
    bytes: &[u8],
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create gallery folder: {e}"))?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)
        .map_err(|e| format!("Failed to create temp gallery file: {e}"))?;
    temp.write_all(bytes)
        .map_err(|e| format!("Failed to write gallery bytes: {e}"))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| format!("Failed to flush gallery file: {e}"))?;

    let stem = sanitize_stem(raw_name);
    for idx in 0u32..10_000 {
        let candidate_name = if idx == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({idx}).{ext}")
        };
        let target = dir.join(candidate_name);
        match temp.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => {
                temp = err.file;
                continue;
            }
            Err(err) => {
                return Err(format!("Failed to persist gallery file: {}", err.error));
            }
        }
    }
    Err("Could not allocate unique gallery filename".into())
}

impl InnerState {
    fn snapshot(&self, enabled: bool, include_pairing: bool) -> PhoneBridgeSnapshot {
        let now = unix_now();
        let otp = if include_pairing {
            self.active_otp
                .as_ref()
                .filter(|o| !o.is_expired(now))
                .cloned()
        } else {
            None
        };
        PhoneBridgeSnapshot {
            enabled,
            connection: self.connection.clone(),
            transports: self.transports.clone(),
            bt_verified: self.bt_verified,
            paired: self.config.paired.clone(),
            notifications: self.notifications.clone(),
            gallery: self.gallery.clone(),
            gallery_has_more: self.gallery_has_more,
            last_clipboard: self.last_clipboard.clone(),
            phone_clipboard_history: self.phone_clipboard_history.clone(),
            qr_svg: if include_pairing {
                self.qr_svg.clone()
            } else {
                String::new()
            },
            manual_code: if include_pairing {
                self.manual_code.clone()
            } else {
                String::new()
            },
            otp,
            pc_name: self.pc_name.clone(),
            port: self.config.port,
            adb_port: self.config.adb_port,
        }
    }

    fn connected_phone_name(&self) -> String {
        if let ConnectionState::Connected { ref phone_name, .. } = self.connection {
            return phone_name.clone();
        }
        self.config
            .paired
            .as_ref()
            .map(|p| p.phone_name.clone())
            .unwrap_or_else(|| "Phone".into())
    }

    fn clear_session_data(&mut self) {
        self.notifications.clear();
        self.gallery.clear();
        self.gallery_has_more = false;
        self.last_clipboard = None;
        self.phone_clipboard_history.clear();
        self.pending_gallery_fetches.clear();
        self.bt_verified = false;
        self.transports.active = "none".into();
        for (_, tx) in self.pending_clipboard_acks.drain() {
            let _ = tx.send(false);
        }
    }

    fn next_phone_clip_id(&mut self) -> String {
        self.phone_clip_seq = self.phone_clip_seq.wrapping_add(1);
        format!("pclip-{}", self.phone_clip_seq)
    }

    fn push_phone_clipboard(&mut self, entry: PhoneClipboardEntry) {
        self.phone_clipboard_history.insert(0, entry);
        while self.phone_clipboard_history.len() > MAX_PHONE_CLIPBOARD_ITEMS {
            self.phone_clipboard_history.pop();
        }
        while self.phone_clipboard_history.len() > 1 {
            let total_ram: usize = self
                .phone_clipboard_history
                .iter()
                .map(PhoneClipboardEntry::approx_bytes)
                .sum();
            if total_ram <= MAX_PHONE_CLIPBOARD_RAM_BYTES {
                break;
            }
            self.phone_clipboard_history.pop();
        }
    }

    fn apply_incoming_clipboard_image(
        &mut self,
        header: &serde_json::Value,
        payload: Vec<u8>,
        auto_clipboard: bool,
    ) -> IncomingEffect {
        let op_id = header
            .get("op_id")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        let raw_ts = header
            .get("timestamp")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let ts = if raw_ts == 0 { unix_now() } else { raw_ts };
        let source = match header.get("source").and_then(|v| v.as_str()) {
            Some("screenshot") => "screenshot".to_string(),
            _ => "clipboard".to_string(),
        };
        let Some((mime, width, height, thumb_data_url)) = validate_clipboard_image(&payload) else {
            return IncomingEffect::ClipboardRejected {
                timestamp: ts,
                op_id,
            };
        };
        let id = self.next_phone_clip_id();
        let entry = PhoneClipboardEntry::Image {
            id: id.clone(),
            mime: mime.to_string(),
            width,
            height,
            bytes: payload.clone(),
            thumb_data_url: thumb_data_url.clone(),
            timestamp: ts,
            source: source.clone(),
            direction: "from_phone".into(),
        };
        self.push_phone_clipboard(entry);
        let summary = if source == "screenshot" {
            format!("Screenshot · {width}×{height}")
        } else {
            format!("Image · {width}×{height}")
        };
        self.last_clipboard = Some(PhoneClipboardItem {
            text: summary.clone(),
            timestamp: ts,
            direction: "from_phone".into(),
        });
        let phone_name = self.connected_phone_name();
        IncomingEffect::ClipboardImage {
            id,
            summary,
            source,
            width,
            height,
            thumb_data_url,
            bytes: payload,
            timestamp: ts,
            auto_copy: auto_clipboard,
            phone_name,
            op_id,
        }
    }

    /// Processes an authenticated protocol message from the connected phone.
    /// Returns optional side-effects to emit or stage on the PC.
    fn apply_incoming(
        &mut self,
        session_gen: u64,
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
                let next_conn = ConnectionState::Connected {
                    transport: reported,
                    phone_name: clean_name,
                    battery_pct: battery_pct.min(100),
                    charging,
                };
                let prev_conn = self.connection.clone();
                let prev_transports = self.transports.clone();
                let prev_bt_verified = self.bt_verified;

                self.connection = next_conn;
                self.transports.active = reported.as_str().into();
                match reported {
                    TransportKind::Wifi => self.transports.wifi_ready = true,
                    TransportKind::Bluetooth => {
                        self.transports.bt_ready = true;
                        self.bt_verified = true;
                    }
                    TransportKind::Usb => self.transports.usb_ready = true,
                }
                if self.connection == prev_conn
                    && self.transports == prev_transports
                    && self.bt_verified == prev_bt_verified
                {
                    IncomingEffect::None
                } else {
                    IncomingEffect::Updated
                }
            }
            BridgeMessage::VerifyBtResponse { bt_ready, .. } => {
                self.transports.bt_ready = bt_ready;
                self.bt_verified = bt_ready;
                IncomingEffect::Updated
            }
            BridgeMessage::ClipboardPush {
                text,
                timestamp,
                op_id,
            } => {
                let trimmed = text.trim();
                if trimmed.is_empty() || text.len() > MAX_CLIPBOARD_BYTES {
                    return IncomingEffect::ClipboardRejected { timestamp, op_id };
                }
                let ts = if timestamp == 0 { unix_now() } else { timestamp };
                let item = PhoneClipboardItem {
                    text: text.clone(),
                    timestamp: ts,
                    direction: "from_phone".into(),
                };
                let clip_id = self.next_phone_clip_id();
                self.push_phone_clipboard(PhoneClipboardEntry::Text {
                    id: clip_id,
                    text: text.clone(),
                    timestamp: ts,
                    sensitive: looks_sensitive_clip(&text),
                    direction: "from_phone".into(),
                });
                let phone_name = self.connected_phone_name();
                self.last_clipboard = Some(item.clone());
                IncomingEffect::Clipboard {
                    item,
                    auto_copy: auto_clipboard,
                    phone_name,
                    op_id,
                }
            }
            BridgeMessage::ClipboardAck { ok, op_id, .. } => {
                if let Some(id) = op_id {
                    if let Some(tx) = self.pending_clipboard_acks.remove(&id) {
                        let _ = tx.send(ok);
                    }
                } else if self.pending_clipboard_acks.len() == 1 {
                    if let Some(key) = self.pending_clipboard_acks.keys().next().cloned() {
                        if let Some(tx) = self.pending_clipboard_acks.remove(&key) {
                            let _ = tx.send(ok);
                        }
                    }
                }
                IncomingEffect::None
            }
            BridgeMessage::NotificationPost {
                id,
                app,
                title,
                text,
                timestamp,
                icon_b64,
                accent_hex,
            } => {
                if id.trim().is_empty() {
                    return IncomingEffect::None;
                }
                // Preserve full notification id so dismiss always round-trips cleanly.
                let notif = PhoneNotification {
                    id,
                    app: app.chars().take(64).collect(),
                    title: title.chars().take(160).collect(),
                    text: text.chars().take(400).collect(),
                    timestamp: if timestamp == 0 { unix_now() } else { timestamp },
                    icon_b64: sanitize_icon_data_url(icon_b64),
                    accent_hex: sanitize_accent_hex(accent_hex),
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
            BridgeMessage::GalleryListResponse {
                items,
                has_more,
                offset,
            } => {
                if offset == 0 {
                    self.gallery = items.into_iter().take(MAX_GALLERY_TOTAL).collect();
                } else {
                    for item in items {
                        if self.gallery.len() >= MAX_GALLERY_TOTAL {
                            break;
                        }
                        if !self.gallery.iter().any(|g| g.id == item.id) {
                            self.gallery.push(item);
                        }
                    }
                }
                self.gallery_has_more = has_more && self.gallery.len() < MAX_GALLERY_TOTAL;
                IncomingEffect::Updated
            }
            BridgeMessage::GalleryFetchResponse {
                id,
                name,
                data_b64,
                ..
            } => {
                if id.trim().is_empty()
                    || !self.pending_gallery_fetches.remove(&(session_gen, id.clone()))
                {
                    return IncomingEffect::None;
                }
                match B64_STD.decode(data_b64.trim()) {
                    Ok(bytes) => match validate_image_magic(&bytes) {
                        Some((_mime, ext)) => IncomingEffect::SaveGalleryFile {
                            photo_id: id,
                            raw_name: name,
                            ext,
                            bytes,
                        },
                        None => IncomingEffect::GallerySaveRejected {
                            photo_id: id,
                            reason: "Unsupported or invalid image payload".into(),
                        },
                    },
                    Err(_) => IncomingEffect::GallerySaveRejected {
                        photo_id: id,
                        reason: "Corrupt base64 image payload".into(),
                    },
                }
            }
            BridgeMessage::Unpair => {
                self.config.paired = None;
                self.config.rotate_token();
                let _ = self.config.save_to(&self.config_path);
                let (svg, manual) = refresh_qr(&self.config, &self.pc_name);
                self.qr_svg = svg;
                self.manual_code = manual;
                self.active_otp = None;
                self.connection = ConnectionState::Unpaired;
                self.outbound_tx = None;
                self.clear_session_data();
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
        phone_name: String,
        op_id: Option<String>,
    },
    ClipboardImage {
        id: String,
        summary: String,
        source: String,
        width: u32,
        height: u32,
        thumb_data_url: String,
        bytes: Vec<u8>,
        timestamp: u64,
        auto_copy: bool,
        phone_name: String,
        op_id: Option<String>,
    },
    ClipboardRejected {
        timestamp: u64,
        op_id: Option<String>,
    },
    Notification(PhoneNotification),
    SaveGalleryFile {
        photo_id: String,
        raw_name: String,
        ext: &'static str,
        bytes: Vec<u8>,
    },
    GallerySaveRejected {
        photo_id: String,
        reason: String,
    },
    Unpaired,
}

#[derive(Debug, PartialEq, Eq)]
enum SessionExit {
    Shutdown,
    Unpaired,
    LinkLost,
}

impl PhoneBridge {
    pub fn load(config_dir: &Path) -> Self {
        let (config, config_path) = PairingConfig::load_or_create(config_dir);
        let pc_name = host_pc_name();
        let (qr_svg, manual_code) = refresh_qr(&config, &pc_name);
        let transports = probe_transport_readiness(None, false);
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
                transports,
                bt_verified: false,
                notifications: Vec::new(),
                gallery: Vec::new(),
                gallery_has_more: false,
                last_clipboard: None,
                phone_clipboard_history: Vec::new(),
                phone_clip_seq: 0,
                qr_svg,
                manual_code,
                active_otp: None,
                otp_cooldown_until: 0,
                outbound_tx: None,
                clipboard_op_seq: 0,
                pending_clipboard_acks: HashMap::new(),
                pending_gallery_fetches: HashSet::new(),
                worker_generation: 0,
                session_generation: 0,
                worker_running: false,
                pairing_leases: HashSet::new(),
            })),
            wake: Arc::new(Condvar::new()),
            shutdown: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn snapshot(&self, enabled: bool, include_pairing: bool) -> PhoneBridgeSnapshot {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot(enabled, include_pairing)
    }

    fn stop_workers(&self, clear_live_data: bool) {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        guard.worker_generation = guard.worker_generation.wrapping_add(1);
        guard.session_generation = guard.session_generation.wrapping_add(1);
        guard.worker_running = false;
        guard.pairing_leases.clear();
        guard.outbound_tx = None;
        if clear_live_data {
            guard.clear_session_data();
            if guard.config.paired.is_none() {
                guard.connection = ConnectionState::Unpaired;
            } else {
                guard.connection = ConnectionState::Disconnected {
                    reason: DISCONNECTED_MESSAGE.into(),
                    tried: Default::default(),
                };
            }
        } else {
            for (_, tx) in guard.pending_clipboard_acks.drain() {
                let _ = tx.send(false);
            }
            guard.pending_gallery_fetches.clear();
        }
        self.wake.notify_all();
    }

    fn ensure_worker(&self, app: &AppHandle, enabled: bool) {
        let (should_run, gen_id, port, pc_name, device_id, expected_token) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let active =
                enabled && (guard.config.paired.is_some() || !guard.pairing_leases.is_empty());
            if !active {
                guard.worker_generation = guard.worker_generation.wrapping_add(1);
                guard.session_generation = guard.session_generation.wrapping_add(1);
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

fn validate_otp_from_state(inner: &Arc<Mutex<InnerState>>, candidate: &str) -> Option<OtpGrant> {
    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
    let now = unix_now();
    if now < guard.otp_cooldown_until {
        return None;
    }
    let outcome = guard.active_otp.as_mut()?.verify_attempt(candidate, now);
    match outcome {
        OtpAttemptOutcome::Accepted => {
            guard.active_otp = None;
            guard.otp_cooldown_until = 0;
            Some(OtpGrant {
                token: guard.config.token.clone(),
                pc_name: guard.pc_name.clone(),
                bt_mac: host_bt_mac(),
                bt_uuid: STARTUP_SPP_UUID.to_string(),
                port: guard.config.port,
                adb_port: guard.config.adb_port,
            })
        }
        OtpAttemptOutcome::LockedOut => {
            guard.active_otp = None;
            guard.otp_cooldown_until = now.saturating_add(OTP_LOCKOUT_COOLDOWN_SECS);
            None
        }
        OtpAttemptOutcome::Expired => {
            guard.active_otp = None;
            None
        }
        OtpAttemptOutcome::Invalid { .. } => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn accept_incoming_session(
    app: &AppHandle,
    inner: &Arc<Mutex<InnerState>>,
    shutdown: &Arc<AtomicBool>,
    gen_id: u64,
    transport: TransportKind,
    peer_ip: Option<String>,
    peer_bt_mac: Option<String>,
    expected_token: &str,
    pc_name: &str,
    mut stream: Box<dyn transport::BridgeStream>,
) -> Option<SessionExit> {
    stream.set_io_timeouts(Duration::from_secs(4), Duration::from_secs(4));
    let handshake = handshake_incoming(&mut stream, expected_token, pc_name, |otp| {
        validate_otp_from_state(inner, otp)
    });
    let Ok(result) = handshake else {
        return None;
    };
    let (phone_name, reported_mac) = match result {
        IncomingHandshake::Authenticated { phone_name, bt_mac }
        | IncomingHandshake::OtpPaired { phone_name, bt_mac } => (phone_name, bt_mac),
    };
    let merged_bt_mac = reported_mac.or(peer_bt_mac);
    let session_gen = {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation != gen_id || shutdown.load(Ordering::Acquire) {
            return None;
        }
        let prev_mac = guard
            .config
            .paired
            .as_ref()
            .and_then(|p| p.phone_bt_mac.clone());
        let prev_ip = guard.config.paired.as_ref().and_then(|p| p.last_ip.clone());
        let prev_serial = guard
            .config
            .paired
            .as_ref()
            .and_then(|p| p.usb_serial.clone());
        let paired = PairedDevice {
            phone_name: phone_name.clone(),
            phone_bt_mac: merged_bt_mac.or(prev_mac),
            last_ip: peer_ip.or(prev_ip),
            usb_serial: prev_serial,
            paired_at: unix_now(),
        };
        guard.config.paired = Some(paired);
        guard.pairing_leases.clear();
        guard.active_otp = None;
        let _ = guard.config.save_to(&guard.config_path);
        guard.session_generation = guard.session_generation.wrapping_add(1);
        let sgen = guard.session_generation;
        guard.connection = ConnectionState::Connected {
            transport,
            phone_name,
            battery_pct: 100,
            charging: false,
        };
        guard.transports = probe_transport_readiness(Some(transport), false);
        if transport == TransportKind::Bluetooth {
            guard.bt_verified = true;
        }
        sgen
    };
    emit_state(app, inner);
    Some(serve_connected_stream(
        app,
        inner,
        shutdown,
        gen_id,
        session_gen,
        transport,
        stream,
    ))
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
    #[cfg(windows)]
    let bt_listener =
        crate::platform::windows::bluetooth::RfcommListener::bind_and_register(STARTUP_SPP_UUID)
            .ok();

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
                !guard.pairing_leases.is_empty(),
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

        // Check for incoming TCP connection from phone (Wi-Fi / Hotspot / QR / OTP pair).
        if let Some(ref listener) = tcp_listener {
            if let Ok((stream, peer_addr)) = listener.accept() {
                let _ = stream.set_nonblocking(false);
                let started = Instant::now();
                if let Some(exit) = accept_incoming_session(
                    &app,
                    &inner,
                    &shutdown,
                    gen_id,
                    TransportKind::Wifi,
                    Some(peer_addr.ip().to_string()),
                    None,
                    &expected_token,
                    &pc_name,
                    Box::new(stream),
                ) {
                    if started.elapsed() >= Duration::from_secs(5) {
                        attempt = 0;
                    }
                    if exit != SessionExit::LinkLost {
                        continue;
                    }
                }
            }
        }

        // Check for incoming Windows Bluetooth RFCOMM connection from paired phone.
        #[cfg(windows)]
        if let Some(ref listener) = bt_listener {
            if let Some((stream, peer_mac)) = listener.accept_nonblocking() {
                let started = Instant::now();
                if let Some(exit) = accept_incoming_session(
                    &app,
                    &inner,
                    &shutdown,
                    gen_id,
                    TransportKind::Bluetooth,
                    None,
                    peer_mac,
                    &expected_token,
                    &pc_name,
                    Box::new(stream),
                ) {
                    if started.elapsed() >= Duration::from_secs(5) {
                        attempt = 0;
                    }
                    if exit != SessionExit::LinkLost {
                        continue;
                    }
                }
            }
        }

        // If paired, attempt active 3-tier outbound failover (Wi-Fi 2.5s -> BT 3s -> USB 2.5s).
        if let Some(paired) = cfg_snapshot.paired.as_ref() {
            {
                let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                if guard.worker_generation != gen_id {
                    break;
                }
                guard.connection = ConnectionState::Connecting {
                    attempt: attempt.saturating_add(1),
                };
                guard.transports.active = "none".into();
            }
            emit_state(&app, &inner);

            let connector = SystemConnector::new(pc_name.clone());
            match try_connect_failover(&connector, &cfg_snapshot, paired) {
                Ok((connected, _tried)) => {
                    let maybe_sgen = {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.worker_generation != gen_id || guard.config.paired.is_none() {
                            None
                        } else {
                            guard.session_generation = guard.session_generation.wrapping_add(1);
                            let sgen = guard.session_generation;
                            guard.connection = ConnectionState::Connected {
                                transport: connected.transport,
                                phone_name: paired.phone_name.clone(),
                                battery_pct: 100,
                                charging: false,
                            };
                            guard.transports =
                                probe_transport_readiness(Some(connected.transport), false);
                            if connected.transport == TransportKind::Bluetooth {
                                guard.bt_verified = true;
                            }
                            Some(sgen)
                        }
                    };
                    let Some(session_gen) = maybe_sgen else {
                        break;
                    };
                    emit_state(&app, &inner);
                    let started = Instant::now();
                    let exit = serve_connected_stream(
                        &app,
                        &inner,
                        &shutdown,
                        gen_id,
                        session_gen,
                        connected.transport,
                        connected.stream,
                    );
                    if started.elapsed() >= Duration::from_secs(5) {
                        attempt = 0;
                    }
                    if exit == SessionExit::Unpaired || exit == SessionExit::Shutdown {
                        continue;
                    }
                    // On LinkLost, fall through to bounded backoff wait (wakeable by Reconnect).
                }
                Err(tried) => {
                    {
                        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                        if guard.worker_generation != gen_id {
                            break;
                        }
                        // Clear stale live battery / connected state immediately.
                        guard.connection = ConnectionState::Disconnected {
                            reason: DISCONNECTED_MESSAGE.into(),
                            tried,
                        };
                        guard.transports = probe_transport_readiness(None, false);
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
            Duration::from_millis(200)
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
        for (_, tx) in guard.pending_clipboard_acks.drain() {
            let _ = tx.send(false);
        }
        guard.pending_gallery_fetches.clear();
    }
}

/// Core active-session liveness loop parameterized by ping/timeout intervals so unit tests
/// can exercise 7s heartbeat timeout and incremental slow transfers deterministically.
fn run_session_loop<F>(
    stream: &mut Box<dyn transport::BridgeStream>,
    rx: &mpsc::Receiver<BridgeMessage>,
    shutdown: &AtomicBool,
    ping_interval: Duration,
    liveness_timeout: Duration,
    mut should_continue: impl FnMut() -> bool,
    mut on_frame: F,
) -> SessionExit
where
    F: FnMut(WireFrame) -> Option<SessionExit>,
{
    stream.set_io_timeouts(ACTIVE_READ_TIMEOUT, ACTIVE_WRITE_TIMEOUT);
    let mut reader = FrameReader::new();
    let mut last_rx_at = Instant::now();
    let mut last_ping_at = Instant::now();

    loop {
        if shutdown.load(Ordering::Acquire) || !should_continue() {
            // Best-effort bounded drain of any final queued unpair frame before exit.
            while let Ok(out_msg) = rx.try_recv() {
                if matches!(out_msg, BridgeMessage::Unpair) {
                    let _ = write_json_frame(stream, &out_msg);
                    break;
                }
            }
            return SessionExit::Shutdown;
        }

        // 1. Flush any queued PC -> Phone commands; any write error terminates the dead link immediately.
        while let Ok(out_msg) = rx.try_recv() {
            let is_unpair = matches!(out_msg, BridgeMessage::Unpair);
            if write_json_frame(stream, &out_msg).is_err() {
                return SessionExit::LinkLost;
            }
            if is_unpair {
                return SessionExit::Unpaired;
            }
        }

        // 2. Send lightweight Ping every 3s to probe half-open sockets.
        if last_ping_at.elapsed() >= ping_interval {
            if write_json_frame(stream, &BridgeMessage::Ping { ts: unix_now() }).is_err() {
                return SessionExit::LinkLost;
            }
            last_ping_at = Instant::now();
        }

        // 3. Enforce hard 7s liveness deadline with no incoming bytes/frame/pong.
        if last_rx_at.elapsed() >= liveness_timeout {
            return SessionExit::LinkLost;
        }

        // 4. Incrementally read next frame (bounded by 2s socket read timeout, never restarts mid-frame).
        match reader.poll(stream) {
            Ok(FramePoll::Progress) => {
                // Healthy slow transfer (e.g., RFCOMM gallery download): refresh liveness and loop
                // so pings / outbound frames can continue flowing.
                last_rx_at = Instant::now();
                continue;
            }
            Ok(FramePoll::WouldBlock) => {
                if last_rx_at.elapsed() >= liveness_timeout {
                    return SessionExit::LinkLost;
                }
                continue;
            }
            Ok(FramePoll::Frame(WireFrame::Json(BridgeMessage::Ping { ts }))) => {
                last_rx_at = Instant::now();
                if write_json_frame(stream, &BridgeMessage::Pong { ts }).is_err() {
                    return SessionExit::LinkLost;
                }
            }
            Ok(FramePoll::Frame(WireFrame::Json(BridgeMessage::Pong { .. }))) => {
                last_rx_at = Instant::now();
            }
            Ok(FramePoll::Frame(WireFrame::Json(BridgeMessage::VerifyBtRequest))) => {
                last_rx_at = Instant::now();
                let mac = host_bt_mac();
                let reply = BridgeMessage::VerifyBtResponse {
                    bt_ready: mac.is_some(),
                    pc_bt_mac: mac,
                };
                if write_json_frame(stream, &reply).is_err() {
                    return SessionExit::LinkLost;
                }
            }
            Ok(FramePoll::Frame(frame)) => {
                last_rx_at = Instant::now();
                if let Some(exit) = on_frame(frame) {
                    return exit;
                }
            }
            Err(_) => return SessionExit::LinkLost,
        }
    }
}

fn serve_connected_stream(
    app: &AppHandle,
    inner: &Arc<Mutex<InnerState>>,
    shutdown: &Arc<AtomicBool>,
    gen_id: u64,
    session_gen: u64,
    transport: TransportKind,
    mut stream: Box<dyn transport::BridgeStream>,
) -> SessionExit {
    let (tx, rx) = mpsc::channel::<BridgeMessage>();
    {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation != gen_id || guard.session_generation != session_gen {
            return SessionExit::Shutdown;
        }
        guard.outbound_tx = Some(tx);
    }

    // Request initial recent gallery thumbnails (24 per page) + verify BT readiness on connect.
    let _ = write_json_frame(
        &mut stream,
        &BridgeMessage::GalleryListRequest {
            offset: 0,
            limit: DEFAULT_GALLERY_LIMIT,
        },
    );
    let _ = write_json_frame(&mut stream, &BridgeMessage::VerifyBtRequest);

    let exit = run_session_loop(
        &mut stream,
        &rx,
        shutdown,
        PING_INTERVAL,
        LIVENESS_TIMEOUT,
        || {
            let guard = inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.worker_generation == gen_id && guard.session_generation == session_gen
        },
        |frame| match frame {
            WireFrame::Json(msg) => {
                let cfg = crate::shelf::config(app);
                let effect = {
                    let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.worker_generation != gen_id || guard.session_generation != session_gen
                    {
                        return Some(SessionExit::Shutdown);
                    }
                    guard.apply_incoming(
                        session_gen,
                        msg,
                        transport,
                        cfg.phone_auto_clipboard,
                        cfg.phone_notifications_enabled,
                    )
                };
                let is_unpaired = effect == IncomingEffect::Unpaired;
                handle_effect(app, inner, effect);
                if is_unpaired {
                    Some(SessionExit::Unpaired)
                } else {
                    None
                }
            }
            WireFrame::Binary { header, payload } => {
                match header.get("type").and_then(|v| v.as_str()) {
                    Some("gallery_file") => {
                        let photo_id = header
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let name = header
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("photo")
                            .to_string();
                        let allowed = {
                            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                            if guard.worker_generation != gen_id
                                || guard.session_generation != session_gen
                            {
                                return Some(SessionExit::Shutdown);
                            }
                            !photo_id.trim().is_empty()
                                && guard
                                    .pending_gallery_fetches
                                    .remove(&(session_gen, photo_id.clone()))
                        };
                        if allowed {
                            let effect = match validate_image_magic(&payload) {
                                Some((_mime, ext)) => IncomingEffect::SaveGalleryFile {
                                    photo_id,
                                    raw_name: name,
                                    ext,
                                    bytes: payload,
                                },
                                None => IncomingEffect::GallerySaveRejected {
                                    photo_id,
                                    reason: "Unsupported or invalid image payload".into(),
                                },
                            };
                            handle_effect(app, inner, effect);
                        }
                    }
                    Some("clipboard_image") => {
                        let cfg = crate::shelf::config(app);
                        let effect = {
                            let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
                            if guard.worker_generation != gen_id
                                || guard.session_generation != session_gen
                            {
                                return Some(SessionExit::Shutdown);
                            }
                            guard.apply_incoming_clipboard_image(
                                &header,
                                payload,
                                cfg.phone_auto_clipboard,
                            )
                        };
                        handle_effect(app, inner, effect);
                    }
                    _ => {}
                }
                None
            }
        },
    );

    // Explicitly close dead socket and clear active transport ONLY if this session is still current.
    drop(stream);
    let mut should_emit = false;
    {
        let mut guard = inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.worker_generation == gen_id && guard.session_generation == session_gen {
            guard.outbound_tx = None;
            for (_, ack_tx) in guard.pending_clipboard_acks.drain() {
                let _ = ack_tx.send(false);
            }
            guard.pending_gallery_fetches.retain(|(sg, _)| *sg != session_gen);
            guard.transports.active = "none".into();
            if exit == SessionExit::LinkLost && guard.config.paired.is_some() {
                guard.connection = ConnectionState::Connecting { attempt: 1 };
                should_emit = true;
            }
        }
    }
    if should_emit {
        emit_state(app, inner);
    }
    exit
}

fn emit_gallery_save_result(app: &AppHandle, id: &str, ok: bool, reason: Option<&str>) {
    let payload = if let Some(r) = reason {
        serde_json::json!({ "id": id, "ok": ok, "reason": r })
    } else {
        serde_json::json!({ "id": id, "ok": ok })
    };
    let _ = app.emit("phone:gallery_save_result", payload);
}

fn send_outbound(inner: &Arc<Mutex<InnerState>>, msg: BridgeMessage) {
    let tx = {
        inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .outbound_tx
            .clone()
    };
    if let Some(tx) = tx {
        let _ = tx.send(msg);
    }
}

fn handle_effect(app: &AppHandle, inner: &Arc<Mutex<InnerState>>, effect: IncomingEffect) {
    match effect {
        IncomingEffect::None => {}
        IncomingEffect::Updated | IncomingEffect::Unpaired => {
            emit_state(app, inner);
        }
        IncomingEffect::ClipboardRejected { timestamp, op_id } => {
            send_outbound(
                inner,
                BridgeMessage::ClipboardAck {
                    ok: false,
                    timestamp,
                    op_id,
                    status: Some("rejected".into()),
                    preview: None,
                },
            );
        }
        IncomingEffect::Clipboard {
            item,
            auto_copy,
            phone_name,
            op_id,
        } => {
            let (ack_ok, ack_status, copied) = if auto_copy {
                #[cfg(windows)]
                {
                    let ok = crate::platform::windows::transfer::copy(
                        &crate::clipboard::Content::Text(item.text.clone()),
                    )
                    .is_ok();
                    if ok {
                        (true, "copied", true)
                    } else {
                        (false, "write_failed", false)
                    }
                }
                #[cfg(not(windows))]
                {
                    (false, "write_failed", false)
                }
            } else {
                (true, "stored_only", false)
            };

            let preview: String = item.text.trim().chars().take(48).collect();
            send_outbound(
                inner,
                BridgeMessage::ClipboardAck {
                    ok: ack_ok,
                    timestamp: item.timestamp,
                    op_id,
                    status: Some(ack_status.into()),
                    preview: if preview.is_empty() {
                        None
                    } else {
                        Some(preview)
                    },
                },
            );

            let _ = app.emit(
                "phone:clipboard",
                serde_json::json!({
                    "kind": "text",
                    "text": item.text,
                    "timestamp": item.timestamp,
                    "auto_copied": copied,
                    "status": ack_status,
                    "phone_name": phone_name,
                }),
            );
            emit_state(app, inner);
        }
        IncomingEffect::ClipboardImage {
            id,
            summary,
            source,
            width,
            height,
            thumb_data_url,
            bytes,
            timestamp,
            auto_copy,
            phone_name,
            op_id,
        } => {
            let (ack_ok, ack_status, copied) = if auto_copy {
                #[cfg(windows)]
                {
                    if crate::platform::windows::transfer::copy_image_bytes(&bytes).is_ok() {
                        (true, "copied", true)
                    } else {
                        (false, "write_failed", false)
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = &bytes;
                    (false, "write_failed", false)
                }
            } else {
                let _ = &bytes;
                (true, "stored_only", false)
            };

            send_outbound(
                inner,
                BridgeMessage::ClipboardAck {
                    ok: ack_ok,
                    timestamp,
                    op_id,
                    status: Some(ack_status.into()),
                    preview: Some(summary.clone()),
                },
            );

            let _ = app.emit(
                "phone:clipboard",
                serde_json::json!({
                    "kind": "image",
                    "id": id,
                    "text": summary,
                    "source": source,
                    "width": width,
                    "height": height,
                    "thumb_data_url": thumb_data_url,
                    "timestamp": timestamp,
                    "auto_copied": copied,
                    "status": ack_status,
                    "phone_name": phone_name,
                }),
            );
            emit_state(app, inner);
        }
        IncomingEffect::Notification(notif) => {
            #[cfg(windows)]
            crate::platform::windows::pc_notifications::record_phone_notification(
                &notif.app,
                &notif.title,
                &notif.text,
            );
            let _ = app.emit("phone:notification", &notif);
            let _ = app.emit(
                "notch:notification",
                serde_json::json!({
                    "id": notif.id,
                    "source": "phone",
                    "app": notif.app,
                    "title": notif.title,
                    "text": notif.text,
                    "timestamp": notif.timestamp,
                    "icon_b64": notif.icon_b64,
                    "accent_hex": notif.accent_hex,
                }),
            );
            emit_state(app, inner);
        }
        IncomingEffect::GallerySaveRejected { photo_id, reason } => {
            emit_gallery_save_result(app, &photo_id, false, Some(&reason));
        }
        IncomingEffect::SaveGalleryFile {
            photo_id,
            raw_name,
            ext,
            bytes,
        } => {
            let cfg = crate::shelf::config(app);
            if !cfg.shelf_enabled {
                emit_gallery_save_result(
                    app,
                    &photo_id,
                    false,
                    Some("File Shelf is disabled in Settings"),
                );
                return;
            }
            let dir = {
                inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .gallery_dir
                    .clone()
            };
            match write_gallery_noclobber(&dir, &raw_name, ext, &bytes) {
                Ok(target) => match crate::shelf::land(app, std::slice::from_ref(&target), "phone", 0) {
                    Ok(()) => {
                        emit_gallery_save_result(app, &photo_id, true, None);
                    }
                    Err(reason) => {
                        let _ = fs::remove_file(&target);
                        emit_gallery_save_result(app, &photo_id, false, Some(&reason));
                    }
                },
                Err(reason) => {
                    emit_gallery_save_result(app, &photo_id, false, Some(&reason));
                }
            }
        }
    }
}

/// Routine status broadcast: pairing secrets (`qr_svg`, `manual_code`, `otp`) are ALWAYS redacted.
fn emit_state(app: &AppHandle, inner: &Arc<Mutex<InnerState>>) {
    let enabled = crate::shelf::config(app).phone_bridge_enabled;
    let snap = inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .snapshot(enabled, false);
    let _ = app.emit("phone:updated", &snap);
}

fn paste_entry_restore_safe(
    app: &AppHandle,
    entry: PhoneClipboardEntry,
    phone_name: &str,
) -> Result<(), String> {
    let preview = match &entry {
        PhoneClipboardEntry::Text { text, .. } => text.trim().chars().take(64).collect::<String>(),
        PhoneClipboardEntry::Image {
            width,
            height,
            source,
            ..
        } => {
            if source == "screenshot" {
                format!("Screenshot · {width}×{height}")
            } else {
                format!("Image · {width}×{height}")
            }
        }
    };
    #[cfg(windows)]
    {
        let payload = match entry {
            PhoneClipboardEntry::Text { text, .. } => {
                crate::platform::windows::transfer::PastePayload::Text(text)
            }
            PhoneClipboardEntry::Image { bytes, .. } => {
                crate::platform::windows::transfer::PastePayload::Image(bytes)
            }
        };
        crate::platform::windows::transfer::paste_restore_safe(payload)?;
    }
    #[cfg(not(windows))]
    {
        let _ = entry;
        return Err("Restore-safe paste requires Windows".into());
    }
    let _ = app.emit(
        "phone:toast",
        serde_json::json!({
            "title": format!("Pasted from {phone_name}"),
            "text": if preview.is_empty() { "Phone clipboard item pasted".to_string() } else { preview },
            "source": "phone",
            "timestamp": unix_now(),
        }),
    );
    Ok(())
}

/// Invoked from the Windows `Ctrl+Shift+V` global hotkey thread.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn paste_latest_from_hotkey(app: &AppHandle) {
    if !crate::shelf::config(app).phone_bridge_enabled {
        return;
    }
    let Some(bridge) = app.try_state::<PhoneBridge>() else {
        return;
    };
    let (entry, phone_name) = {
        let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
        (
            guard.phone_clipboard_history.first().cloned(),
            guard.connected_phone_name(),
        )
    };
    if let Some(item) = entry {
        let _ = paste_entry_restore_safe(app, item, &phone_name);
    } else {
        let _ = app.emit(
            "phone:toast",
            serde_json::json!({
                "title": "Phone Clipboard Vault",
                "text": "No phone clip yet — copy text or take a screenshot on your phone",
                "source": "phone",
                "timestamp": unix_now(),
            }),
        );
    }
}

pub fn configure(app: &AppHandle, settings: &crate::settings::Settings) {
    if let Some(bridge) = app.try_state::<PhoneBridge>() {
        if !settings.phone_bridge_enabled {
            bridge.stop_workers(true);
        } else {
            bridge.ensure_worker(app, true);
        }
        emit_state(app, &bridge.inner);
    }
}

pub fn stop(app: &AppHandle) {
    if let Some(bridge) = app.try_state::<PhoneBridge>() {
        bridge.shutdown.store(true, Ordering::Release);
        bridge.stop_workers(true);
    }
}

fn check_window(window: &WebviewWindow) -> Result<(), String> {
    if matches!(window.label(), "notch" | "dock" | "settings") {
        Ok(())
    } else {
        Err("local shell or settings window required".into())
    }
}

fn check_pairing_window(window: &WebviewWindow) -> Result<(), String> {
    if matches!(window.label(), "notch" | "settings") {
        Ok(())
    } else {
        Err("pairing and unpair actions are only allowed from Notch or Settings".into())
    }
}

#[tauri::command]
pub fn phone_bridge_state(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<PhoneBridgeSnapshot, String> {
    check_window(&window)?;
    let enabled = crate::shelf::config(&app).phone_bridge_enabled;
    let include_pairing = matches!(window.label(), "notch" | "settings");
    let bridge = app.state::<PhoneBridge>();
    Ok(bridge.snapshot(enabled, include_pairing))
}

#[tauri::command]
pub async fn phone_bridge_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    id: Option<String>,
    text: Option<String>,
    offset: Option<u32>,
) -> Result<PhoneBridgeSnapshot, String> {
    check_window(&window)?;
    let cfg = crate::shelf::config(&app);
    let bridge = app.state::<PhoneBridge>();
    let act = action.trim().to_ascii_lowercase();
    let lease_owner = window.label().to_string();
    let include_pairing = matches!(window.label(), "notch" | "settings");

    match act.as_str() {
        "snapshot" | "get" => {}
        "begin_pairing" => {
            check_pairing_window(&window)?;
            if cfg.phone_bridge_enabled {
                {
                    let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.config.paired.is_none() {
                        let (svg, manual) = refresh_qr(&guard.config, &guard.pc_name);
                        guard.qr_svg = svg;
                        guard.manual_code = manual;
                        guard.transports = probe_transport_readiness(None, false);
                        guard.pairing_leases.insert(lease_owner);
                    }
                }
                bridge.ensure_worker(&app, true);
            }
        }
        "generate_otp" | "show_otp" => {
            check_pairing_window(&window)?;
            if !cfg.phone_bridge_enabled {
                return Err("Phone Bridge is disabled in Settings".into());
            }
            {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let now = unix_now();
                if now < guard.otp_cooldown_until {
                    let wait = guard.otp_cooldown_until.saturating_sub(now);
                    return Err(format!(
                        "Too many failed pairing attempts — wait {wait}s before generating a new code"
                    ));
                }
                guard.active_otp = Some(OtpChallenge::generate(now));
                guard.transports = probe_transport_readiness(None, false);
                guard.pairing_leases.insert(lease_owner);
            }
            bridge.ensure_worker(&app, true);
        }
        "verify_bt" => {
            let active_kind = {
                let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                match guard.connection {
                    ConnectionState::Connected { transport, .. } => Some(transport),
                    _ => None,
                }
            };
            let probed = probe_transport_readiness(active_kind, true);
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.transports = probed;
            if let Some(tx) = guard.outbound_tx.as_ref() {
                let _ = tx.send(BridgeMessage::VerifyBtRequest);
            }
        }
        "stop_pairing" => {
            check_pairing_window(&window)?;
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.pairing_leases.remove(&lease_owner);
            if guard.pairing_leases.is_empty() {
                guard.active_otp = None;
                if guard.config.paired.is_none() {
                    guard.worker_generation = guard.worker_generation.wrapping_add(1);
                    guard.session_generation = guard.session_generation.wrapping_add(1);
                    guard.worker_running = false;
                    bridge.wake.notify_all();
                }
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
            check_pairing_window(&window)?;
            let had_outbound = {
                let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(tx) = guard.outbound_tx.as_ref() {
                    let _ = tx.send(BridgeMessage::Unpair);
                    true
                } else {
                    false
                }
            };
            if had_outbound {
                // Bounded best-effort flush window for the outgoing Unpair frame.
                let _ = tauri::async_runtime::spawn_blocking(|| {
                    std::thread::sleep(Duration::from_millis(80));
                })
                .await;
            }
            {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let prev_cfg = guard.config.clone();
                guard.config.paired = None;
                guard.config.rotate_token();
                if let Err(err) = guard.config.save_to(&guard.config_path) {
                    guard.config = prev_cfg;
                    return Err(format!("Failed to persist unpair state: {err}"));
                }
                let (svg, manual) = refresh_qr(&guard.config, &guard.pc_name);
                guard.qr_svg = svg;
                guard.manual_code = manual;
                guard.active_otp = None;
                guard.connection = ConnectionState::Unpaired;
                guard.transports = probe_transport_readiness(None, false);
                guard.clear_session_data();
            }
            bridge.stop_workers(false);
        }
        "regenerate_pairing" => {
            check_pairing_window(&window)?;
            {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let prev_token = guard.config.token.clone();
                guard.config.rotate_token();
                if let Err(err) = guard.config.save_to(&guard.config_path) {
                    guard.config.token = prev_token;
                    return Err(format!("Failed to persist rotated pairing token: {err}"));
                }
                let (svg, manual) = refresh_qr(&guard.config, &guard.pc_name);
                guard.qr_svg = svg;
                guard.manual_code = manual;
                guard.active_otp = None;
            }
            if cfg.phone_bridge_enabled {
                let existing_leases = {
                    bridge
                        .inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .pairing_leases
                        .clone()
                };
                bridge.stop_workers(false);
                {
                    let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.pairing_leases = existing_leases;
                }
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
            if clip_text.len() > MAX_CLIPBOARD_BYTES {
                return Err("Clipboard text exceeds 256 KiB limit".into());
            }
            let ts = unix_now();
            let (op_id, ack_rx, phone_name) = {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let tx = guard
                    .outbound_tx
                    .as_ref()
                    .cloned()
                    .ok_or_else(|| "Phone is not connected".to_string())?;
                guard.clipboard_op_seq = guard.clipboard_op_seq.wrapping_add(1);
                let op_id = format!("clip-{}", guard.clipboard_op_seq);
                let (ack_tx, ack_rx) = mpsc::channel::<bool>();
                guard.pending_clipboard_acks.insert(op_id.clone(), ack_tx);
                if tx
                    .send(BridgeMessage::ClipboardPush {
                        text: clip_text.clone(),
                        timestamp: ts,
                        op_id: Some(op_id.clone()),
                    })
                    .is_err()
                {
                    guard.pending_clipboard_acks.remove(&op_id);
                    return Err("Failed to queue clipboard message".to_string());
                }
                (op_id, ack_rx, guard.connected_phone_name())
            };

            // Wait for phone's `clipboard_ack` off the IPC command thread without holding state lock.
            let ack_res = tauri::async_runtime::spawn_blocking(move || {
                ack_rx.recv_timeout(CLIPBOARD_ACK_TIMEOUT)
            })
            .await
            .map_err(|_| "Clipboard confirmation task aborted".to_string())?;

            match ack_res {
                Ok(true) => {
                    let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.last_clipboard = Some(PhoneClipboardItem {
                        text: clip_text,
                        timestamp: ts,
                        direction: "from_pc".into(),
                    });
                }
                Ok(false) => {
                    return Err(format!("{phone_name} could not accept clipboard"));
                }
                Err(_) => {
                    let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.pending_clipboard_acks.remove(&op_id);
                    return Err(format!("No clipboard confirmation from {phone_name}"));
                }
            }
        }
        "copy_phone_clipboard" => {
            let entry = {
                let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(ref target_id) = id {
                    guard
                        .phone_clipboard_history
                        .iter()
                        .find(|e| e.id() == target_id)
                        .cloned()
                } else {
                    guard
                        .phone_clipboard_history
                        .first()
                        .cloned()
                        .or_else(|| {
                            guard.last_clipboard.as_ref().map(|c| {
                                PhoneClipboardEntry::Text {
                                    id: "latest".into(),
                                    text: c.text.clone(),
                                    timestamp: c.timestamp,
                                    sensitive: false,
                                    direction: c.direction.clone(),
                                }
                            })
                        })
                }
            }
            .ok_or_else(|| "No phone clipboard item available".to_string())?;
            #[cfg(windows)]
            {
                match entry {
                    PhoneClipboardEntry::Text { text, .. } => {
                        crate::platform::windows::transfer::copy(&crate::clipboard::Content::Text(
                            text,
                        ))?;
                    }
                    PhoneClipboardEntry::Image { bytes, .. } => {
                        crate::platform::windows::transfer::copy_image_bytes(&bytes)?;
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let _ = entry;
            }
        }
        "paste_phone_clipboard" => {
            let (entry, phone_name) = {
                let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let found = if let Some(ref target_id) = id {
                    guard
                        .phone_clipboard_history
                        .iter()
                        .find(|e| e.id() == target_id)
                        .cloned()
                } else {
                    guard.phone_clipboard_history.first().cloned()
                };
                (found, guard.connected_phone_name())
            };
            let entry = entry.ok_or_else(|| "No phone clipboard item to paste".to_string())?;
            paste_entry_restore_safe(&app, entry, &phone_name)?;
        }
        "remove_phone_clipboard" => {
            let target_id = id.ok_or_else(|| "Clipboard entry id required".to_string())?;
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.phone_clipboard_history.retain(|e| e.id() != target_id);
        }
        "clear_phone_clipboard" => {
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.phone_clipboard_history.clear();
            guard.last_clipboard = None;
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
                    offset: 0,
                    limit: DEFAULT_GALLERY_LIMIT,
                });
            }
        }
        "load_more_gallery" => {
            let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            let next_offset = offset.unwrap_or(guard.gallery.len() as u32);
            let tx = guard
                .outbound_tx
                .as_ref()
                .ok_or_else(|| "Phone is not connected".to_string())?;
            tx.send(BridgeMessage::GalleryListRequest {
                offset: next_offset,
                limit: DEFAULT_GALLERY_LIMIT,
            })
            .map_err(|_| "Failed to request more photos".to_string())?;
        }
        "save_to_shelf" => {
            if !cfg.shelf_enabled {
                return Err("File Shelf is disabled in Settings".into());
            }
            let target_id = id.ok_or_else(|| "Photo id required".to_string())?;
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            let tx = guard
                .outbound_tx
                .as_ref()
                .cloned()
                .ok_or_else(|| "Phone is not connected".to_string())?;
            let sgen = guard.session_generation;
            guard
                .pending_gallery_fetches
                .insert((sgen, target_id.clone()));
            if tx
                .send(BridgeMessage::GalleryFetchRequest {
                    id: target_id.clone(),
                })
                .is_err()
            {
                guard.pending_gallery_fetches.remove(&(sgen, target_id));
                return Err("Failed to request photo".to_string());
            }
        }
        _ => return Err(format!("Unsupported phone_bridge action: {action}")),
    }

    let snap = bridge.snapshot(cfg.phone_bridge_enabled, include_pairing);
    emit_state(&app, &bridge.inner);
    Ok(snap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::authenticate_incoming;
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

    impl BridgeStream for DuplexMock {}

    /// Simulates a half-open dead socket that always times out on read (never returns EOF).
    struct HalfOpenSilentSocket {
        written: Vec<u8>,
    }

    impl std::io::Read for HalfOpenSilentSocket {
        fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(Duration::from_millis(10));
            Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "silent peer",
            ))
        }
    }

    impl std::io::Write for HalfOpenSilentSocket {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl BridgeStream for HalfOpenSilentSocket {}

    /// Simulates a slow chunked stream with intermittent `TimedOut` reads mid-frame.
    struct SlowChunkedStream {
        data: Vec<u8>,
        pos: usize,
        step: usize,
        written: Vec<u8>,
    }

    impl std::io::Read for SlowChunkedStream {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.step += 1;
            if self.pos >= self.data.len() {
                return Ok(0);
            }
            if self.step.is_multiple_of(2) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "slow rfcomm pause",
                ));
            }
            let take = 3.min(buf.len()).min(self.data.len() - self.pos);
            buf[..take].copy_from_slice(&self.data[self.pos..self.pos + take]);
            self.pos += take;
            Ok(take)
        }
    }

    impl std::io::Write for SlowChunkedStream {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl BridgeStream for SlowChunkedStream {}

    struct MockConnector {
        wifi_ok: bool,
        bt_ok: bool,
        usb_ok: bool,
    }

    impl TransportConnector for MockConnector {
        fn try_wifi(
            &self,
            _: &PairingConfig,
            _: &PairedDevice,
        ) -> Result<Box<dyn BridgeStream>, String> {
            if self.wifi_ok {
                Ok(Box::new(DuplexMock::new(vec![])))
            } else {
                Err("Wi-Fi off".into())
            }
        }
        fn try_bluetooth(
            &self,
            _: &PairingConfig,
            _: &PairedDevice,
        ) -> Result<Box<dyn BridgeStream>, String> {
            if self.bt_ok {
                Ok(Box::new(DuplexMock::new(vec![])))
            } else {
                Err("BT off".into())
            }
        }
        fn try_usb(
            &self,
            _: &PairingConfig,
            _: &PairedDevice,
        ) -> Result<Box<dyn BridgeStream>, String> {
            if self.usb_ok {
                Ok(Box::new(DuplexMock::new(vec![])))
            } else {
                Err("No USB cable".into())
            }
        }
    }

    #[test]
    fn framing_json_and_binary_roundtrip_and_incremental_timeout_preservation() {
        let mut buf = Vec::new();
        let msg = BridgeMessage::Heartbeat {
            phone_name: "Pixel 9".into(),
            battery_pct: 84,
            charging: true,
            transport: TransportKind::Wifi,
        };
        protocol::write_json_frame(&mut buf, &msg).unwrap();
        let decoded = protocol::read_frame(&mut Cursor::new(buf.clone())).unwrap();
        assert_eq!(decoded, WireFrame::Json(msg.clone()));

        // Incremental FrameReader survives intermittent TimedOut reads mid-frame without restarting.
        let mut slow = SlowChunkedStream {
            data: buf,
            pos: 0,
            step: 0,
            written: Vec::new(),
        };
        let mut reader = FrameReader::new();
        let mut timeouts = 0;
        let frame = loop {
            match reader.poll(&mut slow).unwrap() {
                FramePoll::Frame(f) => break f,
                FramePoll::Progress => {}
                FramePoll::WouldBlock => timeouts += 1,
            }
        };
        assert!(timeouts > 0);
        assert_eq!(frame, WireFrame::Json(msg));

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
        assert!(authenticate_incoming(
            &mut mock_bad,
            "super-secret-256-bit-token-value-123456",
            "MyPC"
        )
        .is_err());
        let reply_bad = protocol::read_frame(&mut Cursor::new(mock_bad.written)).unwrap();
        assert!(matches!(
            reply_bad,
            WireFrame::Json(BridgeMessage::AuthError { .. })
        ));
    }

    #[test]
    fn otp_generation_five_attempt_lockout_and_token_issuance() {
        let now = 1_700_000_000u64;
        let mut challenge = OtpChallenge::generate(now);
        assert_eq!(challenge.code.len(), 6);
        assert!(challenge.code.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(challenge.formatted.len(), 7);
        assert_eq!(challenge.expires_at, now + pairing::OTP_TTL_SECS);

        // Enforce strict 5 failed attempts lockout
        let wrong = if challenge.code == "000000" {
            "111111"
        } else {
            "000000"
        };
        for expected_rem in [4u8, 3, 2, 1] {
            assert_eq!(
                challenge.verify_attempt(wrong, now + 1),
                OtpAttemptOutcome::Invalid {
                    remaining: expected_rem
                }
            );
        }
        assert_eq!(
            challenge.verify_attempt(wrong, now + 2),
            OtpAttemptOutcome::LockedOut
        );
        // Even the real code is rejected after 5 failed attempts!
        assert_eq!(
            challenge.verify_attempt(&challenge.code.clone(), now + 3),
            OtpAttemptOutcome::LockedOut
        );

        // Fresh challenge accepts raw or spaced OTP within TTL
        let fresh = OtpChallenge::generate(now);
        assert!(fresh.verify(&fresh.code, now + 30));
        assert!(fresh.verify(&fresh.formatted, now + 120));
        assert!(!fresh.verify(&fresh.code, now + 121));

        // Handshake issues token + config on valid OTP
        let cfg = PairingConfig::fresh();
        let mut req_bytes = Vec::new();
        protocol::write_json_frame(
            &mut req_bytes,
            &BridgeMessage::PairOtpRequest {
                otp: fresh.formatted.clone(),
                phone_name: "Pixel 6a".into(),
                bt_mac: Some("11:22:33:44:55:66".into()),
            },
        )
        .unwrap();
        let mut mock = DuplexMock::new(req_bytes);
        let res = handshake_incoming(&mut mock, &cfg.token, "Studio-PC", |otp| {
            if fresh.verify(otp, now + 5) {
                Some(OtpGrant {
                    token: cfg.token.clone(),
                    pc_name: "Studio-PC".into(),
                    bt_mac: Some("AA:BB:CC:DD:EE:FF".into()),
                    bt_uuid: STARTUP_SPP_UUID.into(),
                    port: cfg.port,
                    adb_port: cfg.adb_port,
                })
            } else {
                None
            }
        })
        .unwrap();
        assert_eq!(
            res,
            IncomingHandshake::OtpPaired {
                phone_name: "Pixel 6a".into(),
                bt_mac: Some("11:22:33:44:55:66".into()),
            }
        );
        let reply = protocol::read_frame(&mut Cursor::new(mock.written)).unwrap();
        match reply {
            WireFrame::Json(BridgeMessage::PairOtpResponse {
                ok,
                token,
                pc_name,
                bt_uuid,
                ..
            }) => {
                assert!(ok);
                assert_eq!(token.as_deref(), Some(cfg.token.as_str()));
                assert_eq!(pc_name.as_deref(), Some("Studio-PC"));
                assert_eq!(bt_uuid.as_deref(), Some(STARTUP_SPP_UUID));
            }
            other => panic!("expected PairOtpResponse, got {other:?}"),
        }
    }

    #[test]
    fn gallery_noclobber_and_pending_request_binding() {
        let dir = tempfile::tempdir().unwrap();
        let jpeg_a = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x01, 0x02];
        let jpeg_b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x03, 0x04];

        let p1 = write_gallery_noclobber(dir.path(), "IMG_001.jpg", "jpg", &jpeg_a).unwrap();
        let p2 = write_gallery_noclobber(dir.path(), "IMG_001.jpg", "jpg", &jpeg_b).unwrap();
        assert_ne!(p1, p2);
        assert_eq!(fs::read(&p1).unwrap(), jpeg_a);
        assert_eq!(fs::read(&p2).unwrap(), jpeg_b);

        // Unsolicited gallery_file is rejected; pending request is accepted with magic-derived ext.
        let bridge = PhoneBridge::load(dir.path());
        let mut guard = bridge.inner.lock().unwrap();
        let unsolicited = guard.apply_incoming(
            1,
            BridgeMessage::GalleryFetchResponse {
                id: "g99".into(),
                name: "../evil.exe".into(),
                mime: "image/jpeg".into(),
                data_b64: B64_STD.encode(&jpeg_a),
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert_eq!(unsolicited, IncomingEffect::None);

        guard.pending_gallery_fetches.insert((1, "g1".into()));
        let accepted = guard.apply_incoming(
            1,
            BridgeMessage::GalleryFetchResponse {
                id: "g1".into(),
                name: "../IMG_001.exe".into(),
                mime: "application/octet-stream".into(),
                data_b64: B64_STD.encode(&jpeg_a),
            },
            TransportKind::Wifi,
            false,
            true,
        );
        match accepted {
            IncomingEffect::SaveGalleryFile {
                photo_id,
                ext,
                bytes,
                ..
            } => {
                assert_eq!(photo_id, "g1");
                assert_eq!(ext, "jpg");
                assert_eq!(bytes, jpeg_a);
            }
            other => panic!("expected SaveGalleryFile, got {other:?}"),
        }

        // Non-image magic bytes are rejected even when pending.
        guard.pending_gallery_fetches.insert((1, "g2".into()));
        let rejected = guard.apply_incoming(
            1,
            BridgeMessage::GalleryFetchResponse {
                id: "g2".into(),
                name: "not_an_image.jpg".into(),
                mime: "image/jpeg".into(),
                data_b64: B64_STD.encode(b"MZ_not_a_jpeg"),
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert!(matches!(
            rejected,
            IncomingEffect::GallerySaveRejected { .. }
        ));
    }

    #[test]
    fn liveness_timeout_triggers_failover_and_clears_stale_battery() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let paired = PairedDevice {
            phone_name: "Pixel 6a".into(),
            phone_bt_mac: Some("AA:BB:CC:11:22:33".into()),
            last_ip: Some("192.168.1.99".into()),
            usb_serial: None,
            paired_at: 1,
        };
        {
            let mut guard = bridge.inner.lock().unwrap();
            guard.config.paired = Some(paired.clone());
            guard.connection = ConnectionState::Connected {
                transport: TransportKind::Wifi,
                phone_name: "Pixel 6a".into(),
                battery_pct: 34,
                charging: false,
            };
            guard.transports.active = "wifi".into();
        }

        // Half-open silent socket must break out as LinkLost once liveness deadline passes.
        let mut silent: Box<dyn BridgeStream> = Box::new(HalfOpenSilentSocket {
            written: Vec::new(),
        });
        let (_tx, rx) = mpsc::channel();
        let shutdown = AtomicBool::new(false);
        let exit = run_session_loop(
            &mut silent,
            &rx,
            &shutdown,
            Duration::from_millis(20),
            Duration::from_millis(60),
            || true,
            |_| None,
        );
        assert_eq!(exit, SessionExit::LinkLost);

        // Subsequent 3-tier failover when all 3 are off -> Disconnected with zero stale battery.
        let cfg = bridge.inner.lock().unwrap().config.clone();
        let dead_connector = MockConnector {
            wifi_ok: false,
            bt_ok: false,
            usb_ok: false,
        };
        let tried = try_connect_failover(&dead_connector, &cfg, &paired)
            .err()
            .unwrap();
        {
            let mut guard = bridge.inner.lock().unwrap();
            guard.connection = ConnectionState::Disconnected {
                reason: DISCONNECTED_MESSAGE.into(),
                tried,
            };
            guard.transports.active = "none".into();
        }
        let snap = bridge.snapshot(true, false);
        assert_eq!(snap.transports.active, "none");
        assert!(snap.qr_svg.is_empty(), "routine status snapshot must redact QR");
        assert!(snap.manual_code.is_empty(), "routine status snapshot must redact manual code");
        assert!(snap.otp.is_none(), "routine status snapshot must redact OTP");
        let json = serde_json::to_value(&snap.connection).unwrap();
        assert_eq!(json["status"], "disconnected");
        assert!(json.get("battery_pct").is_none());
    }

    #[test]
    fn session_generation_guard_and_clipboard_op_id_matching() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let guard = bridge.inner.lock().unwrap();

        // Session generation increments monotonically on stop_workers
        let gen_before = guard.session_generation;
        drop(guard);
        bridge.stop_workers(false);
        let mut guard = bridge.inner.lock().unwrap();
        let sgen = guard.session_generation;
        assert_ne!(sgen, gen_before);

        // Clipboard ACK matches by op_id so stale ACKs never confirm a newer send.
        let (tx1, rx1) = mpsc::channel();
        let (tx2, rx2) = mpsc::channel();
        guard.pending_clipboard_acks.insert("clip-1".into(), tx1);
        guard.pending_clipboard_acks.insert("clip-2".into(), tx2);

        guard.apply_incoming(
            sgen,
            BridgeMessage::ClipboardAck {
                ok: true,
                timestamp: 100,
                op_id: Some("clip-1".into()),
                status: Some("copied".into()),
                preview: None,
            },
            TransportKind::Wifi,
            true,
            true,
        );
        assert!(rx1.try_recv().unwrap());
        assert!(rx2.try_recv().is_err(), "clip-2 must not be resolved by clip-1 ACK");

        guard.apply_incoming(
            sgen,
            BridgeMessage::ClipboardAck {
                ok: false,
                timestamp: 101,
                op_id: Some("clip-2".into()),
                status: Some("write_failed".into()),
                preview: None,
            },
            TransportKind::Wifi,
            true,
            true,
        );
        assert!(!rx2.try_recv().unwrap());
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
            usb_serial: None,
            paired_at: 1,
        };

        // 1. Wi-Fi wins when available
        let c1 = MockConnector {
            wifi_ok: true,
            bt_ok: true,
            usb_ok: true,
        };
        let (conn1, _) = try_connect_failover(&c1, &cfg, &paired).unwrap();
        assert_eq!(conn1.transport, TransportKind::Wifi);

        // 2. Wi-Fi fails -> Bluetooth wins
        let c2 = MockConnector {
            wifi_ok: false,
            bt_ok: true,
            usb_ok: true,
        };
        let (conn2, tried2) = try_connect_failover(&c2, &cfg, &paired).unwrap();
        assert_eq!(conn2.transport, TransportKind::Bluetooth);
        assert_eq!(tried2.wifi, "Wi-Fi off");

        // 3. Wi-Fi + Bluetooth fail -> USB wins
        let c3 = MockConnector {
            wifi_ok: false,
            bt_ok: false,
            usb_ok: true,
        };
        let (conn3, tried3) = try_connect_failover(&c3, &cfg, &paired).unwrap();
        assert_eq!(conn3.transport, TransportKind::Usb);
        assert_eq!(tried3.bluetooth, "BT off");

        // 4. All 3 fail -> Disconnected with all reasons
        let c4 = MockConnector {
            wifi_ok: false,
            bt_ok: false,
            usb_ok: false,
        };
        let err = try_connect_failover(&c4, &cfg, &paired).err().unwrap();
        assert_eq!(err.wifi, "Wi-Fi off");
        assert_eq!(err.bluetooth, "BT off");
        assert_eq!(err.usb, "No USB cable");

        // Total failover connect budget stays strictly under 10s
        let total_budget = transport::WIFI_CONNECT_BUDGET
            + transport::BT_CONNECT_BUDGET
            + transport::USB_CONNECT_BUDGET;
        assert!(total_budget < Duration::from_secs(10));

        // Exponential backoff schedule: 3s -> 8s -> 15s cap
        assert_eq!(backoff_duration(0), Duration::from_secs(3));
        assert_eq!(backoff_duration(1), Duration::from_secs(8));
        assert_eq!(backoff_duration(2), Duration::from_secs(15));
        assert_eq!(backoff_duration(9), Duration::from_secs(15));
    }

    #[test]
    fn incoming_messages_full_notif_id_heartbeat_dedup_and_gallery_pagination() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let mut guard = bridge.inner.lock().unwrap();

        // First heartbeat updates state; identical steady heartbeat returns None (no churn).
        let hb = BridgeMessage::Heartbeat {
            phone_name: "OnePlus 13".into(),
            battery_pct: 72,
            charging: false,
            transport: TransportKind::Bluetooth,
        };
        assert_eq!(
            guard.apply_incoming(1, hb.clone(), TransportKind::Bluetooth, false, true),
            IncomingEffect::Updated
        );
        assert!(guard.bt_verified);
        assert_eq!(
            guard.apply_incoming(1, hb, TransportKind::Bluetooth, false, true),
            IncomingEffect::None
        );

        // Long notification ID (> 96 chars) is preserved verbatim so dismiss always matches.
        let long_id = format!("0|com.whatsapp|12345|{}", "x".repeat(120));
        let valid_png = "data:image/png;base64,iVBORw0KGgo=";
        let eff_notif = guard.apply_incoming(
            1,
            BridgeMessage::NotificationPost {
                id: long_id.clone(),
                app: "WhatsApp".into(),
                title: "Alex".into(),
                text: "See you at 6".into(),
                timestamp: 101,
                icon_b64: Some(valid_png.into()),
                accent_hex: Some("#25D366".into()),
            },
            TransportKind::Bluetooth,
            false,
            true,
        );
        assert!(matches!(eff_notif, IncomingEffect::Notification(_)));
        assert_eq!(guard.notifications[0].id, long_id);

        let eff_dis = guard.apply_incoming(
            1,
            BridgeMessage::NotificationDismiss { id: long_id },
            TransportKind::Bluetooth,
            false,
            true,
        );
        assert_eq!(eff_dis, IncomingEffect::Updated);
        assert!(guard.notifications.is_empty());

        // Remote Unpair clears last_clipboard too.
        guard.last_clipboard = Some(PhoneClipboardItem {
            text: "secret".into(),
            timestamp: 102,
            direction: "from_phone".into(),
        });
        assert_eq!(
            guard.apply_incoming(1, BridgeMessage::Unpair, TransportKind::Wifi, false, true),
            IncomingEffect::Unpaired
        );
        assert!(guard.last_clipboard.is_none());

        // Gallery pagination
        let mk = |id: &str| GalleryThumb {
            id: id.into(),
            name: format!("{id}.jpg"),
            mime: "image/jpeg".into(),
            width: 400,
            height: 300,
            timestamp: 102,
            thumb_data_url: "data:image/jpeg;base64,/9j/".into(),
        };
        guard.apply_incoming(
            1,
            BridgeMessage::GalleryListResponse {
                items: vec![mk("g1"), mk("g2")],
                has_more: true,
                offset: 0,
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert_eq!(guard.gallery.len(), 2);
        assert!(guard.gallery_has_more);

        guard.apply_incoming(
            1,
            BridgeMessage::GalleryListResponse {
                items: vec![mk("g2"), mk("g3")],
                has_more: false,
                offset: 2,
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert_eq!(guard.gallery.len(), 3);
        assert!(!guard.gallery_has_more);
    }

    #[test]
    fn phone_clipboard_vault_text_image_validation_and_bounds() {
        let tmp = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(tmp.path());
        let mut guard = bridge.inner.lock().unwrap();

        // 1. Valid 2x2 PNG screenshot lands in phone_clipboard_history with auto_copy=false (stored_only).
        let mut png_bytes = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(2, 2)
            .write_to(&mut png_bytes, image::ImageFormat::Png)
            .unwrap();
        let raw_png = png_bytes.into_inner();
        let hdr = serde_json::json!({
            "type": "clipboard_image",
            "op_id": "img-1",
            "mime": "image/png",
            "width": 2,
            "height": 2,
            "timestamp": 200,
            "source": "screenshot"
        });
        let eff = guard.apply_incoming_clipboard_image(&hdr, raw_png.clone(), false);
        match eff {
            IncomingEffect::ClipboardImage {
                auto_copy,
                width,
                height,
                source,
                thumb_data_url,
                op_id,
                ..
            } => {
                assert!(!auto_copy);
                assert_eq!((width, height), (2, 2));
                assert_eq!(source, "screenshot");
                assert!(thumb_data_url.starts_with("data:image/jpeg;base64,"));
                assert_eq!(op_id.as_deref(), Some("img-1"));
            }
            other => panic!("expected ClipboardImage effect, got {other:?}"),
        }
        assert_eq!(guard.phone_clipboard_history.len(), 1);

        // 2. Invalid magic bytes and oversized payloads are rejected cleanly.
        let bad_eff =
            guard.apply_incoming_clipboard_image(&hdr, b"not a real image".to_vec(), false);
        assert!(matches!(bad_eff, IncomingEffect::ClipboardRejected { .. }));
        let huge = vec![0x89u8; MAX_CLIPBOARD_IMAGE_BYTES + 1];
        assert!(validate_clipboard_image(&huge).is_none());

        // 3. 20-item ring buffer cap is enforced.
        for i in 0..25u64 {
            let eff_txt = guard.apply_incoming(
                1,
                BridgeMessage::ClipboardPush {
                    text: format!("clip-{i}"),
                    timestamp: 300 + i,
                    op_id: Some(format!("op-{i}")),
                },
                TransportKind::Wifi,
                false,
                true,
            );
            assert!(matches!(eff_txt, IncomingEffect::Clipboard { auto_copy: false, .. }));
        }
        assert_eq!(guard.phone_clipboard_history.len(), MAX_PHONE_CLIPBOARD_ITEMS);

        // 4. 32 MiB total RAM cap evicts oldest large entries while keeping newest.
        guard.phone_clipboard_history.clear();
        for i in 0..5u64 {
            guard.push_phone_clipboard(PhoneClipboardEntry::Image {
                id: format!("big-{i}"),
                mime: "image/png".into(),
                width: 100,
                height: 100,
                bytes: vec![1u8; 10 * 1024 * 1024], // 10 MiB each
                thumb_data_url: String::new(),
                timestamp: 400 + i,
                source: "screenshot".into(),
                direction: "from_phone".into(),
            });
        }
        let total_ram: usize = guard
            .phone_clipboard_history
            .iter()
            .map(PhoneClipboardEntry::approx_bytes)
            .sum();
        assert!(total_ram <= MAX_PHONE_CLIPBOARD_RAM_BYTES);
        assert_eq!(guard.phone_clipboard_history.len(), 3);
        assert_eq!(guard.phone_clipboard_history[0].id(), "big-4");
    }
}
