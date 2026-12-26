//! Zero-cloud Phone Bridge public facade, state store, and Tauri commands.
//! Spawns ZERO background threads or sockets when unpaired or disabled.

pub mod clipboard_vault;
pub mod continuity;
pub mod gallery_store;
pub mod pairing;
pub mod protocol;
pub mod qr;
pub mod session;
pub mod session_crypto;
pub mod transport;

use base64::{engine::general_purpose::STANDARD as B64_STD, Engine};
use clipboard_vault::{
    looks_sensitive_clip, validate_clipboard_image, ClipboardVault, CLIPBOARD_ACK_TIMEOUT,
    MAX_CLIPBOARD_BYTES,
};
use continuity::{
    is_privileged_phone_window, CallAutopauseTracker, FileBeamQueue, IncomingFileBeamStore,
};
use gallery_store::{validate_image_magic, PendingGalleryFetches, MAX_GALLERY_TOTAL};
use pairing::{build_qr_svg, OtpChallenge, PairedDevice, PairingConfig};
use protocol::{
    sanitize_accent_hex, sanitize_icon_data_url, BridgeMessage, GalleryThumb, PhoneClipboardEntry,
    PhoneClipboardItem, PhoneNotification, TransportKind, DEFAULT_GALLERY_LIMIT,
};
use serde::{Deserialize, Serialize};
use session::{run_bridge_worker, IncomingEffect};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
        Arc, Condvar, Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

// A reply must match both the operation and the original notification.
type PendingActions = std::collections::HashMap<(String, String), Sender<Result<(), String>>>;
use transport::{ConnectionState, TransportReadiness, DISCONNECTED_MESSAGE};

const MAX_NOTIFICATIONS: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcNotificationItem {
    pub id: String,
    pub source: String,
    pub app: String,
    pub title: String,
    pub text: String,
    pub timestamp: u64,
    #[serde(default)]
    pub timestamp_ms: u64,
}

fn current_pc_notifications() -> Vec<PcNotificationItem> {
    #[cfg(windows)]
    {
        crate::platform::windows::pc_notifications::recent_pc_notifications()
            .into_iter()
            .map(|n| PcNotificationItem {
                id: n.id,
                source: n.source,
                app: n.app,
                title: n.title,
                text: n.text,
                timestamp: n.timestamp,
                timestamp_ms: n.timestamp_ms,
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhoneBridgeSnapshot {
    #[serde(default)]
    pub snapshot_revision: u64,
    pub enabled: bool,
    pub connection: ConnectionState,
    pub transports: TransportReadiness,
    pub bt_verified: bool,
    pub paired: Option<PairedDevice>,
    pub notifications: Vec<PhoneNotification>,
    #[serde(default)]
    pub pc_notifications: Vec<PcNotificationItem>,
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
    pub ringing: bool,
    pub ring_error: Option<String>,
    pub pending_handoffs: Vec<serde_json::Value>,
}

#[derive(Debug)]
pub(crate) struct InnerState {
    pub(crate) config: PairingConfig,
    pub(crate) config_path: PathBuf,
    pub(crate) gallery_dir: PathBuf,
    pub(crate) pc_name: String,
    pub(crate) connection: ConnectionState,
    pub(crate) transports: TransportReadiness,
    pub(crate) bt_verified: bool,
    pending_actions: PendingActions,
    pub(crate) notifications: Vec<PhoneNotification>,
    pub(crate) gallery: Vec<GalleryThumb>,
    pub(crate) gallery_has_more: bool,
    pub(crate) clipboard: ClipboardVault,
    pub(crate) qr_svg: String,
    pub(crate) manual_code: String,
    pub(crate) active_otp: Option<OtpChallenge>,
    pub(crate) otp_cooldown_until: u64,
    pub(crate) outbound_tx: Option<Sender<BridgeMessage>>,
    pub(crate) pending_gallery_fetches: PendingGalleryFetches,
    pub(crate) file_beams: FileBeamQueue,
    pub(crate) incoming_beams: IncomingFileBeamStore,
    pub(crate) call_tracker: CallAutopauseTracker,
    pub(crate) ringing: bool,
    pending_ring: Option<String>,
    ring_error: Option<String>,
    pending_handoffs: Vec<serde_json::Value>,
    pub(crate) continuity_op_seq: u64,
    pub(crate) worker_generation: u64,
    pub(crate) session_generation: u64,
    pub(crate) worker_running: bool,
    pub(crate) pairing_leases: HashSet<String>,
}

pub struct PhoneBridge {
    inner: Arc<Mutex<InnerState>>,
    wake: Arc<Condvar>,
    shutdown: Arc<AtomicBool>,
}

pub(crate) fn clipboard_seq() -> u32 {
    #[cfg(windows)]
    {
        crate::platform::windows::transfer::sequence()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

#[cfg(windows)]
pub(crate) fn sync_pc(app: &AppHandle, value: &crate::clipboard::Capture, seq: u32) {
    use crate::clipboard::{hash, Capture};
    let Some(bridge) = app.try_state::<PhoneBridge>() else {
        return;
    };
    if bridge
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .outbound_tx
        .is_none()
    {
        return;
    }
    let timestamp = unix_now();
    let (digest, msg) = match value {
        Capture::Text(t) if !t.trim().is_empty() && t.len() <= MAX_CLIPBOARD_BYTES => (
            hash(t.as_bytes()),
            BridgeMessage::ClipboardPush {
                text: t.clone(),
                sensitive: looks_sensitive_clip(t),
                timestamp,
                op_id: Some(format!("sync-{seq}")),
            },
        ),
        Capture::Image(b, fmt) => {
            let Some(img) = crate::clipboard::decode(b, *fmt) else {
                return;
            };
            let mut png = std::io::Cursor::new(Vec::new());
            if img.write_to(&mut png, image::ImageFormat::Png).is_err()
                || png.position() > protocol::MAX_CLIPBOARD_IMAGE_BYTES as u64
            {
                return;
            }
            let data = png.into_inner();
            (
                hash(&data),
                BridgeMessage::LocalImage {
                    bytes: data,
                    width: img.width(),
                    height: img.height(),
                    seq,
                    timestamp,
                },
            )
        }
        _ => return,
    };
    let cfg = crate::shelf::config(app);
    if !cfg.phone_bridge_enabled || !cfg.phone_auto_clipboard {
        return;
    }
    let still_current = clipboard_seq() == seq;
    let mut g = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
    if still_current && g.outbound_tx.is_some() && g.clipboard.sync.pc(digest, seq) {
        if let Some(tx) = &g.outbound_tx {
            let _ = tx.send(msg);
        }
    }
}

pub(crate) fn unix_now() -> u64 {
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

pub(crate) fn host_ips() -> Vec<String> {
    #[cfg(windows)]
    {
        crate::platform::windows::net::local_ipv4_addresses()
    }
    #[cfg(not(windows))]
    {
        vec![]
    }
}

pub(crate) fn host_bt_mac() -> Option<String> {
    #[cfg(windows)]
    {
        crate::platform::windows::bluetooth::local_bluetooth_mac()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub(crate) fn probe_transport_readiness(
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

fn private_snapshot_value<T: Clone + Default>(value: &T, safe: bool) -> T {
    if safe { T::default() } else { value.clone() }
}

#[test]
fn safe_mode_snapshot_does_not_serialize_private_content() {
    let sentinel = vec!["PRIVATE-CLIP-SENTINEL".to_string()];
    assert!(private_snapshot_value(&sentinel, true).is_empty());
    assert_eq!(private_snapshot_value(&sentinel, false), sentinel);
    assert_eq!(private_snapshot_value(&Some("PRIVATE-LAST"), true), None);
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
        let safe = crate::safe_mode::active();
        static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        PhoneBridgeSnapshot {
            // Snapshot construction is serialized by the bridge mutex; assigning
            // here lets renderers reject late event/IPC delivery.
            snapshot_revision: REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1,
            enabled,
            connection: self.connection.clone(),
            transports: self.transports.clone(),
            bt_verified: self.bt_verified,
            paired: self.config.paired.clone(),
            notifications: private_snapshot_value(&self.notifications, safe),
            pc_notifications: if safe { Vec::new() } else { current_pc_notifications() },
            gallery: private_snapshot_value(&self.gallery, safe),
            gallery_has_more: !safe && self.gallery_has_more,
            last_clipboard: private_snapshot_value(&self.clipboard.last_clipboard, safe),
            phone_clipboard_history: private_snapshot_value(&self.clipboard.history, safe),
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
            ringing: self.ringing,
            ring_error: self.ring_error.clone(),
            pending_handoffs: private_snapshot_value(&self.pending_handoffs, safe),
        }
    }

    pub(crate) fn next_continuity_op_id(&mut self, prefix: &str) -> String {
        self.continuity_op_seq = self.continuity_op_seq.wrapping_add(1).max(1);
        format!("{prefix}-{}", self.continuity_op_seq)
    }

    pub(crate) fn connected_phone_name(&self) -> String {
        if let ConnectionState::Connected { ref phone_name, .. } = self.connection {
            return phone_name.clone();
        }
        self.config
            .paired
            .as_ref()
            .map(|p| p.phone_name.clone())
            .unwrap_or_else(|| "Phone".into())
    }

    fn resolve_action(&mut self, op: String, id: String, ok: bool, reason: Option<String>) {
        if let Some(tx) = self.pending_actions.remove(&(op, id)) {
            let _ = tx.send(if ok {
                Ok(())
            } else {
                Err(reason
                    .unwrap_or_else(|| "Phone declined request".into())
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(100)
                    .collect())
            });
        }
    }
    fn clear_session_data(&mut self) {
        self.pending_actions.clear();
        self.file_beams.fail_all("Revoked", "Phone");
        self.incoming_beams.clear_all();
        self.call_tracker = CallAutopauseTracker::default();
        self.pending_handoffs.clear();
        self.pending_ring = None;
        self.ring_error = None;
        self.active_otp = None;
        self.notifications.clear();
        self.gallery.clear();
        self.gallery_has_more = false;
        self.clipboard.clear_all();
        self.pending_gallery_fetches.clear_all();
        self.bt_verified = false;
        self.ringing = false;
        self.transports.active = "none".into();
    }

    #[cfg(test)]
    pub(crate) fn apply_incoming_clipboard_image(&mut self, header: &serde_json::Value, payload: Vec<u8>, auto_clipboard: bool) -> IncomingEffect {
        self.apply_incoming_clipboard_image_at(header, payload, auto_clipboard, 0)
    }
    pub(crate) fn apply_incoming_clipboard_image_at(
        &mut self,
        header: &serde_json::Value,
        payload: Vec<u8>,
        auto_clipboard: bool,
        seq: u32,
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
            Some("gallery") => "gallery".into(),
            Some("screenshot") => "screenshot".to_string(),
            _ => "clipboard".to_string(),
        };
        let Some(clipboard_vault::ValidatedImage {
            mime,
            width,
            height,
            thumb: thumb_data_url,
            dib,
        }) = validate_clipboard_image(&payload)
        else {
            return IncomingEffect::ClipboardRejected {
                timestamp: ts,
                op_id,
            };
        };
        let decision =
            self.clipboard
                .sync
                .receive(&crate::clipboard::hash(&payload), raw_ts, op_id.as_deref(), auto_clipboard);
        let auto_clipboard = match decision {
            Some(mirror) => mirror,
            None if source == "gallery" => false,
            None => {
                return IncomingEffect::ClipboardReplay {
                    timestamp: ts,
                    op_id,
                }
            }
        };
        let id = self.clipboard.next_clip_id();
        let sensitive = header.get("sensitive").and_then(|v| v.as_bool()).unwrap_or(false);
        let payload = Arc::new(payload);
        let entry = PhoneClipboardEntry::Image {
            dib: dib.clone(),
            id: id.clone(),
            mime: mime.to_string(),
            width,
            height,
            bytes: Arc::clone(&payload),
            thumb_data_url: if sensitive { String::new() } else { thumb_data_url.clone() },
            timestamp: ts,
            source: source.clone(),
            sensitive,
            direction: "from_phone".into(),
        };
        self.clipboard.push_entry(entry);
        let summary = if source == "screenshot" {
            format!("Screenshot · {width}×{height}")
        } else {
            format!("Image · {width}×{height}")
        };
        self.clipboard.last_clipboard = Some(PhoneClipboardItem {
            id: id.clone(),
            sensitive,
            text: summary.clone(),
            timestamp: ts,
            direction: "from_phone".into(),
        });
        let phone_name = self.connected_phone_name();
        IncomingEffect::ClipboardImage {
            generation: self.session_generation,
            seq,
            dib,
            id,
            summary,
            source,
            width,
            height,
            thumb_data_url,
            bytes: payload,
            timestamp: ts,
            sensitive,
            auto_copy: auto_clipboard,
            phone_name,
            op_id,
        }
    }

    /// Processes an authenticated protocol message from the connected phone.
    #[cfg(test)]
    pub(crate) fn apply_incoming(&mut self, session_gen: u64, msg: BridgeMessage, transport: TransportKind, auto_clipboard: bool, notifications_enabled: bool) -> IncomingEffect {
        self.apply_incoming_at(session_gen, msg, transport, auto_clipboard, notifications_enabled, 0)
    }
    pub(crate) fn apply_incoming_at(
        &mut self,
        session_gen: u64,
        msg: BridgeMessage,
        transport: TransportKind,
        auto_clipboard: bool,
        notifications_enabled: bool,
        seq: u32,
    ) -> IncomingEffect {
        match msg {
            BridgeMessage::Heartbeat {
                phone_name,
                battery_pct,
                charging,
                transport: _,
            } => {
                let reported = transport;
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
                    battery_pct: Some(battery_pct.min(100)),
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
                sensitive,
                timestamp,
                op_id,
            } => {
                let trimmed = text.trim();
                if trimmed.is_empty() || text.len() > MAX_CLIPBOARD_BYTES {
                    return IncomingEffect::ClipboardRejected { timestamp, op_id };
                }
                let ts = if timestamp == 0 {
                    unix_now()
                } else {
                    timestamp
                };
                let Some(auto_clipboard) = self.clipboard.sync.receive(
                    &crate::clipboard::hash(text.as_bytes()),
                    timestamp,
                    op_id.as_deref(),
                    auto_clipboard,
                ) else {
                    return IncomingEffect::ClipboardReplay {
                        timestamp: ts,
                        op_id,
                    };
                };
                let clip_id = self.clipboard.next_clip_id();
                let sensitive = sensitive || looks_sensitive_clip(&text);
                let item = PhoneClipboardItem {
                    id: clip_id.clone(),
                    sensitive,
                    text: text.clone(),
                    timestamp: ts,
                    direction: "from_phone".into(),
                };
                self.clipboard.push_entry(PhoneClipboardEntry::Text {
                    id: clip_id,
                    text: text.clone(),
                    timestamp: ts,
                    sensitive,
                    direction: "from_phone".into(),
                });
                let phone_name = self.connected_phone_name();
                self.clipboard.last_clipboard = Some(item.clone());
                IncomingEffect::Clipboard {
                    generation: self.session_generation,
                    seq,
                    item,
                    auto_copy: auto_clipboard,
                    phone_name,
                    op_id,
                }
            }
            BridgeMessage::ClipboardAck { ok, op_id, .. } => {
                self.clipboard.resolve_ack(op_id, ok);
                IncomingEffect::None
            }
            BridgeMessage::NotificationReplyAck {
                op_id,
                id,
                ok,
                reason,
            } if op_id.starts_with("reply-") => {
                self.resolve_action(op_id, id, ok, reason);
                IncomingEffect::None
            }
            BridgeMessage::PhoneActionAck { op_id, ok, reason } if op_id.starts_with("phone-") => {
                self.resolve_action(op_id, String::new(), ok, reason);
                IncomingEffect::None
            }
            BridgeMessage::HandoffAck { op_id, ok, reason } if op_id.starts_with("link-") => {
                self.resolve_action(op_id, String::new(), ok, reason);
                IncomingEffect::None
            }
            BridgeMessage::NotificationPost {
                can_reply,
                action_revision,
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
                let action_revision = action_revision.filter(|revision| valid_action_revision(revision));
                let notif = PhoneNotification {
                    can_reply: can_reply && action_revision.is_some(),
                    action_revision,
                    id,
                    app: app.chars().take(64).collect(),
                    title: title.chars().take(160).collect(),
                    text: text.chars().take(400).collect(),
                    timestamp: if timestamp == 0 {
                        unix_now()
                    } else {
                        timestamp
                    },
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
            BridgeMessage::NotificationSync { active_ids } => {
                let live: HashSet<&str> = active_ids.iter().map(String::as_str).collect();
                let before = self.notifications.len();
                self.notifications.retain(|n| live.contains(n.id.as_str()));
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
                id, name, data_b64, ..
            } => {
                if id.trim().is_empty() || !self.pending_gallery_fetches.take(session_gen, &id) {
                    return IncomingEffect::None;
                }
                match B64_STD.decode(data_b64.trim()) {
                    Ok(bytes) if self.pending_gallery_fetches.take_clip(session_gen, &id) => self
                        .apply_incoming_clipboard_image_at(
                            &serde_json::json!({"source":"gallery"}),
                            bytes,
                            auto_clipboard,
                            seq,
                        ),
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
            BridgeMessage::FileBeamStart {
                transfer_id,
                name,
                mime: _,
                total_bytes,
                total_chunks,
            } => {
                let staging_dir = self.gallery_dir.join(".staging");
                match self.incoming_beams.start(
                    &staging_dir,
                    transfer_id.clone(),
                    name,
                    total_bytes,
                    total_chunks,
                ) {
                    Ok(()) => IncomingEffect::None,
                    Err(reason) => IncomingEffect::IncomingBeamRejected {
                        transfer_id,
                        reason,
                    },
                }
            }
            BridgeMessage::FileBeamAck {
                transfer_id,
                ok,
                saved_path,
                reason,
            } => {
                let phone_name = self.connected_phone_name();
                if let Some(progress) =
                    self.file_beams
                        .handle_ack(&transfer_id, ok, saved_path, reason, &phone_name)
                {
                    IncomingEffect::BeamProgress(progress)
                } else {
                    IncomingEffect::None
                }
            }
            BridgeMessage::FileBeamCancel {
                transfer_id,
                reason,
            } => {
                self.incoming_beams.cancel(&transfer_id);
                let phone_name = self.connected_phone_name();
                let why = reason.as_deref().unwrap_or("Cancelled by phone");
                if let Some((_tid, progress)) =
                    self.file_beams
                        .cancel_transfer(Some(&transfer_id), why, &phone_name)
                {
                    IncomingEffect::BeamProgress(progress)
                } else {
                    IncomingEffect::None
                }
            }
            BridgeMessage::HandoffOpen {
                op_id,
                url,
                title,
                source_app,
                timestamp_sec,
            } => match continuity::handoff_link(&url) {
                Ok(clean_url) => {
                    let phone_name = self.connected_phone_name();
                    self.pending_handoffs.retain(|row| row["op_id"] != op_id);
                    self.pending_handoffs.insert(0,serde_json::json!({"op_id":op_id,"url":clean_url,
                        "title":title.as_deref().unwrap_or_default().chars().take(180).collect::<String>(),"timestamp_sec":timestamp_sec}));
                    self.pending_handoffs.truncate(10);
                    IncomingEffect::HandoffOpen {
                        removed: crate::link_cleaner::removed(&url, &clean_url),
                        op_id,
                        url: clean_url,
                        title: title
                            .map(|s| s.trim().chars().take(180).collect::<String>())
                            .filter(|s| !s.is_empty()),
                        source_app: source_app
                            .map(|s| s.trim().chars().take(64).collect::<String>())
                            .filter(|s| !s.is_empty()),
                        timestamp_sec,
                        phone_name,
                    }
                }
                Err(reason) => IncomingEffect::HandoffRejected {
                    op_id,
                    reason: reason.to_string(),
                },
            },
            BridgeMessage::CallState {
                state,
                caller_name,
                number_hint,
                timestamp,
            } => IncomingEffect::CallState {
                state,
                caller_name,
                number_hint,
                timestamp: if timestamp == 0 {
                    unix_now()
                } else {
                    timestamp
                },
            },
            BridgeMessage::RingPhoneAck {
                ringing,
                op_id,
                reason,
            } => {
                if self.pending_ring.as_deref() != Some(&op_id) {
                    return IncomingEffect::None;
                }
                self.pending_ring = None;
                self.ring_error = reason;
                self.ringing = ringing;
                IncomingEffect::Updated
            }
            BridgeMessage::Unpair => {
                let mut next = self.config.clone();
                next.paired = None;
                next.rotate_token();
                if let Err(err) = next.save_to(&self.config_path) {
                    eprintln!("Forget failed: {err}");
                    return IncomingEffect::None;
                }
                self.config = next;
                self.session_generation = self.session_generation.wrapping_add(1);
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

fn valid_action_revision(revision: &str) -> bool {
    !revision.is_empty() && revision.len() <= 128
        && revision.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

fn reply_revision_matches(notifications: &[PhoneNotification], id: &str, revision: Option<&str>) -> bool {
    revision.filter(|r| valid_action_revision(r)).is_some_and(|r| {
        notifications.iter().any(|n| n.id == id && n.can_reply && n.action_revision.as_deref() == Some(r))
    })
}

pub(crate) fn send_action(
    app: &AppHandle,
    action: &str,
    id: &str,
    text: &str,
) -> Result<(), String> {
    send_action_with_revision(app, action, id, text, None)
}

fn send_action_with_revision(
    app: &AppHandle,
    action: &str,
    id: &str,
    text: &str,
    action_revision: Option<&str>,
) -> Result<(), String> {
    if !crate::shelf::config(app).phone_bridge_enabled || crate::safe_mode::active() {
        return Err("Phone actions unavailable".into());
    }
    let bridge = app.state::<PhoneBridge>();
    let (tx, rx) = std::sync::mpsc::channel();
    let key = {
        let mut g = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.config.paired.is_none() || !matches!(g.connection, ConnectionState::Connected { .. }) {
            return Err("Phone not connected".into());
        }
        if g.pending_actions.len() >= 16 {
            return Err("Phone busy".into());
        }
        let prefix = match action {
            "notification_reply" => "reply",
            "open_on_phone" => "link",
            _ => "phone",
        };
        let op_id = g.next_continuity_op_id(prefix);
        let key = (
            op_id.clone(),
            if prefix == "reply" {
                id.to_owned()
            } else {
                String::new()
            },
        );
        let msg = match action {
            "notification_reply" => {
                if !reply_revision_matches(&g.notifications, id, action_revision) {
                    return Err("Notification changed or reply unavailable".into());
                }
                BridgeMessage::NotificationReply {
                    op_id,
                    id: id.into(),
                    text: continuity::reply_text(text)?,
                    action_revision: action_revision.map(str::to_owned),
                }
            }
            "open_on_phone" => continuity::outbound_link(op_id, text.trim())?,
            _ => BridgeMessage::PhoneAction {
                op_id,
                action: action.into(),
                target: continuity::phone_target(action, text)?,
            },
        };
        g.outbound_tx
            .as_ref()
            .ok_or("Phone not connected")?
            .send(msg)
            .map_err(|_| "Phone not connected")?;
        g.pending_actions.insert(key.clone(), tx);
        key
    };
    let result = rx.recv_timeout(std::time::Duration::from_secs(8));
    bridge
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pending_actions
        .remove(&key);
    result.map_err(|_| "No phone confirmation")?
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
                pending_actions: Default::default(),
                notifications: Vec::new(),
                gallery: Vec::new(),
                gallery_has_more: false,
                clipboard: ClipboardVault::default(),
                qr_svg,
                manual_code,
                active_otp: None,
                otp_cooldown_until: 0,
                outbound_tx: None,
                pending_gallery_fetches: PendingGalleryFetches::default(),
                file_beams: FileBeamQueue::default(),
                incoming_beams: IncomingFileBeamStore::default(),
                call_tracker: CallAutopauseTracker::default(),
                ringing: false,
                pending_ring: None,
                ring_error: None,
                pending_handoffs: Vec::new(),
                continuity_op_seq: 0,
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
        guard.pending_actions.clear();
        guard.file_beams.fail_all("Session revoked", "Phone");
        guard.incoming_beams.clear_all();
        guard.call_tracker = CallAutopauseTracker::default();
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
            guard.clipboard.fail_all_pending_acks();
            guard.pending_gallery_fetches.clear_all();
        }
        self.wake.notify_all();
    }

    fn ensure_worker(&self, app: &AppHandle, enabled: bool) {
        let (should_run, gen_id, port, pc_name, device_id) = {
            let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let active =
                enabled && (guard.config.paired.is_some() || !guard.pairing_leases.is_empty());
            if !active {
                guard.worker_generation = guard.worker_generation.wrapping_add(1);
                guard.session_generation = guard.session_generation.wrapping_add(1);
                guard.worker_running = false;
                guard.outbound_tx = None;
                guard.pending_actions.clear();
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
                    handle, inner, wake, shutdown, gen_id, port, pc_name, device_id,
                );
            });
    }
}

/// Routine status broadcast: pairing secrets (`qr_svg`, `manual_code`, `otp`) are ALWAYS redacted.
pub(crate) fn emit_state(app: &AppHandle, inner: &Arc<Mutex<InnerState>>) {
    let enabled = crate::shelf::config(app).phone_bridge_enabled;
    let snap = inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .snapshot(enabled, false);
    #[cfg(windows)]
    crate::platform::windows::watchers::sync_phone_hotkeys(app, &crate::shelf::config(app));
    for target in ["notch", "settings"] {
        if target == "notch" && crate::safe_mode::active() {
            continue;
        }
        let _ = app.emit_to(target, "phone:updated", &snap);
        let _ = app.emit_to(target, "phone:state", &snap);
    }
}

#[cfg(windows)]
pub(crate) fn clipboard_image_for_drag(app: &AppHandle, id: &str) -> Result<Arc<Vec<u8>>, String> {
    if crate::safe_mode::active() { return Err("Safe Mode is active".into()); }
    let bridge = app.state::<PhoneBridge>();
    let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
    match guard.clipboard.find_for_copy(Some(id)) {
        Some(PhoneClipboardEntry::Image { bytes, .. }) => Ok(bytes),
        _ => Err("Phone screenshot unavailable".into()),
    }
}

fn paste_entry_restore_safe(
    app: &AppHandle,
    entry: PhoneClipboardEntry,
    phone_name: &str,
    target: usize,
) -> Result<(), String> {
    if crate::safe_mode::active() { return Err("Safe Mode is active".into()); }
    let preview = match &entry {
        PhoneClipboardEntry::Text {
            sensitive: true, ..
        } => "Sensitive phone clip".into(),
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
            PhoneClipboardEntry::Image { bytes, dib, .. } => {
                crate::platform::windows::transfer::PastePayload::Image(bytes, dib)
            }
        };
        crate::platform::windows::transfer::paste_restore_safe(payload, target)?;
    }
    #[cfg(not(windows))]
    {
        let _ = (entry, target);
        return Err("Restore-safe paste requires Windows".into());
    }
    if !crate::safe_mode::active() {
    let _ = app.emit_to("notch",
        "phone:toast",
        serde_json::json!({
            "title": format!("Pasted from {phone_name}"),
            "text": if preview.is_empty() { "Phone clipboard item pasted".to_string() } else { preview },
            "source": "phone",
            "timestamp": unix_now(),
        }),
    );
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn push_selection(app: &AppHandle, target: usize) -> Result<(), String> {
    let bridge = app.state::<PhoneBridge>();
    let settings = crate::shelf::config(app);
    if !settings.phone_bridge_enabled
        || !settings.push_selection_hotkey
        || crate::safe_mode::active()
    {
        return Err("Phone push unavailable".into());
    }
    let generation = {
        let g = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.config.paired.is_none()
            || g.outbound_tx.is_none()
            || !matches!(g.connection, ConnectionState::Connected { .. })
        {
            return Err("Phone not connected".into());
        }
        g.session_generation
    };
    let text = crate::platform::windows::transfer::selection_text(target)?;
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err("Selection too large".into());
    }
    let (op, rx) = {
        let mut g = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
        if generation != g.session_generation || crate::safe_mode::active() {
            return Err("Phone not connected".into());
        }
        let tx = g.outbound_tx.clone().ok_or("Phone not connected")?;
        let (op, rx) = g.clipboard.register_outbound_op();
        if tx
            .send(BridgeMessage::ClipboardPush {
                sensitive: looks_sensitive_clip(&text),
                text,
                timestamp: unix_now(),
                op_id: Some(op.clone()),
            })
            .is_err()
        {
            g.clipboard.cancel_outbound_op(&op);
            return Err("Phone not connected".into());
        }
        (op, rx)
    };
    if rx.recv_timeout(CLIPBOARD_ACK_TIMEOUT) == Ok(true) {
        return Ok(());
    }
    bridge
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clipboard
        .cancel_outbound_op(&op);
    Err("Phone did not confirm".into())
}

/// Invoked from the Windows `Ctrl+Shift+V` global hotkey thread.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn paste_latest_from_hotkey(app: &AppHandle, target: usize) {
    let settings = crate::shelf::config(app);
    if !settings.phone_bridge_enabled || !settings.phone_clipboard_hotkeys_enabled {
        return;
    }
    let Some(bridge) = app.try_state::<PhoneBridge>() else {
        return;
    };
    let (entry, phone_name) = {
        let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.config.paired.is_none() {
            return;
        }
        (
            guard.clipboard.find_for_paste(None),
            guard.connected_phone_name(),
        )
    };
    if let Some(item) = entry {
        if let Err(reason) = paste_entry_restore_safe(app, item, &phone_name, target) {
            let _=app.emit_to("notch","phone:toast",serde_json::json!({
                "title":"Phone paste failed","text":reason,"source":"phone","timestamp":unix_now()
            }));
        }
    } else {
        let _ = app.emit_to(
            "notch",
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

#[cfg(windows)]
pub fn paired(app: &AppHandle) -> bool {
    app.try_state::<PhoneBridge>().is_some_and(|bridge| {
        bridge
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .config
            .paired
            .is_some()
    })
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
    if matches!(window.label(), "notch" | "settings") {
        Ok(())
    } else {
        Err("local shell or settings window required".into())
    }
}

fn check_pairing_window(window: &WebviewWindow) -> Result<(), String> {
    if is_privileged_phone_window(window.label()) {
        Ok(())
    } else {
        Err("pairing, unpair, and ring actions are only allowed from Notch or Settings".into())
    }
}

/// Returns `(phone_name, transport_label)` if Phone Bridge is enabled and currently connected.
pub fn connected_phone_info(app: &AppHandle) -> Option<(String, String)> {
    if !crate::shelf::config(app).phone_bridge_enabled {
        return None;
    }
    let bridge = app.try_state::<PhoneBridge>()?;
    let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
    match &guard.connection {
        ConnectionState::Connected {
            transport,
            phone_name,
            ..
        } => {
            let link = match transport {
                TransportKind::Wifi => "Wi-Fi",
                TransportKind::Bluetooth => "Bluetooth",
                TransportKind::Usb => "USB",
            };
            Some((phone_name.clone(), link.to_string()))
        }
        _ => None,
    }
}

/// Validates and enqueues local dropped files to stream to the connected phone in 256 KiB chunks.
pub fn enqueue_file_beams(app: &AppHandle, paths: Vec<PathBuf>) -> Result<(), String> {
    if !crate::shelf::config(app).phone_bridge_enabled {
        return Err("Phone Bridge is disabled in Settings".into());
    }
    let bridge = app
        .try_state::<PhoneBridge>()
        .ok_or_else(|| "Phone Bridge unavailable".to_string())?;
    let (queued, phone_name) = {
        let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.outbound_tx.is_none()
            || !matches!(guard.connection, ConnectionState::Connected { .. })
        {
            return Err("Phone is not connected".into());
        }
        let peer = guard
            .config
            .paired
            .as_ref()
            .ok_or("No paired device")?
            .peer_device_id
            .clone();
        let generation = guard.session_generation;
        let queued = guard.file_beams.enqueue_paths(&paths, &peer, generation)?;
        (queued, guard.connected_phone_name())
    };
    if let Some(first) = queued.first() {
        let _ = app.emit_to(
            "notch",
            "phone:beam_progress",
            continuity::FileBeamProgress {
                transfer_id: first.transfer_id.clone(),
                name: first.name.clone(),
                sent_bytes: 0,
                total_bytes: first.total_bytes,
                pct: 0,
                state: "sending".into(),
                phone_name: Some(phone_name),
                saved_path: None,
                reason: None,
            },
        );
    }
    Ok(())
}

#[tauri::command]
pub fn taskbar_phone_count(app: AppHandle, window: WebviewWindow) -> Result<usize, String> {
    if window.label() != "taskbar-island" && !window.label().starts_with("living-") {
        return Err("Island required".into());
    }
    let bridge = app.state::<PhoneBridge>();
    let phone_count = bridge
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .notifications
        .len();
    #[cfg(windows)]
    let pc_count = crate::platform::windows::pc_notifications::pc_notification_count();
    #[cfg(not(windows))]
    let pc_count = 0usize;
    Ok(phone_count + pc_count)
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
    action_revision: Option<String>,
) -> Result<PhoneBridgeSnapshot, String> {
    let act = action.trim().to_ascii_lowercase();
    if window.label() != "living-menu" || !matches!(act.as_str(),"snapshot"|"dismiss_notification"|"clear_notifications"|"notification_reply") {
        check_window(&window)?;
    }
    let cfg = crate::shelf::config(&app);
    let bridge = app.state::<PhoneBridge>();
    // Actions exposing clipboard, notification, photo or handoff content must
    // not remain reachable via a stale button or explicit IPC while sharing.
    if crate::safe_mode::active() && !matches!(act.as_str(), "snapshot" | "get" | "stop_pairing") {
        return Err("Phone content is hidden in Screen-Share Safe Mode".into());
    }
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
                if guard.config.paired.is_some() {
                    return Err("Forget the paired phone first.".into());
                }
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
            {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let prev_cfg = guard.config.clone();
                guard.config.paired = None;
                guard.config.rotate_token();
                if let Err(err) = guard.config.save_to(&guard.config_path) {
                    guard.config = prev_cfg;
                    return Err(format!("Failed to persist unpair state: {err}"));
                }
                guard.session_generation = guard.session_generation.wrapping_add(1);
                if let Some(tx) = guard.outbound_tx.take() {
                    let _ = tx.send(BridgeMessage::Unpair);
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
        "notification_reply" | "open_on_phone" | "dial" | "whatsapp" => {
            let handle = app.clone();
            let name = act.clone();
            tauri::async_runtime::spawn_blocking(move || {
                send_action_with_revision(
                    &handle,
                    &name,
                    &id.unwrap_or_default(),
                    &text.unwrap_or_default(),
                    action_revision.as_deref(),
                )
            })
            .await
            .map_err(|_| "Phone task interrupted")??;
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
                let (op_id, ack_rx) = guard.clipboard.register_outbound_op();
                if tx
                    .send(BridgeMessage::ClipboardPush {
                        sensitive: looks_sensitive_clip(&clip_text),
                        text: clip_text.clone(),
                        timestamp: ts,
                        op_id: Some(op_id.clone()),
                    })
                    .is_err()
                {
                    guard.clipboard.cancel_outbound_op(&op_id);
                    return Err("Failed to queue clipboard message".to_string());
                }
                (op_id, ack_rx, guard.connected_phone_name())
            };

            let ack_res = tauri::async_runtime::spawn_blocking(move || {
                ack_rx.recv_timeout(CLIPBOARD_ACK_TIMEOUT)
            })
            .await
            .map_err(|_| "Clipboard confirmation task aborted".to_string())?;

            match ack_res {
                Ok(true) => {
                    let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                    guard.clipboard.last_clipboard = Some(PhoneClipboardItem {
                        id: op_id.clone(),
                        sensitive: looks_sensitive_clip(&clip_text),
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
                    guard.clipboard.cancel_outbound_op(&op_id);
                    return Err(format!("No clipboard confirmation from {phone_name}"));
                }
            }
        }
        "copy_phone_clipboard" => {
            let entry = {
                let guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.clipboard.find_for_copy(id.as_deref())
            }
            .ok_or_else(|| "No phone clipboard item available".to_string())?;
            #[cfg(windows)]
            {
                match entry {
                    PhoneClipboardEntry::Text { text, sensitive, .. } => {
                        crate::platform::windows::transfer::mirror(text.as_bytes(), None, None, sensitive)?;
                    }
                    PhoneClipboardEntry::Image { bytes, dib, sensitive, .. } => {
                        let pixels = match dib {
                            Some(d) => d,
                            None => validate_clipboard_image(&bytes)
                                .and_then(|v| v.dib)
                                .ok_or("Invalid phone image")?,
                        };
                        crate::platform::windows::transfer::mirror(&bytes, Some(&pixels), None, sensitive)?;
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
                (
                    guard.clipboard.find_for_paste(id.as_deref()),
                    guard.connected_phone_name(),
                )
            };
            let entry = entry.ok_or_else(|| "No phone clipboard item to paste".to_string())?;
            #[cfg(windows)]
            let target = crate::platform::windows::transfer::foreground_id();
            #[cfg(not(windows))]
            let target = 0;
            paste_entry_restore_safe(&app, entry, &phone_name, target)?;
        }
        "remove_phone_clipboard" => {
            let target_id = id.ok_or_else(|| "Clipboard entry id required".to_string())?;
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.clipboard.remove_entry(&target_id);
        }
        "clear_phone_clipboard" => {
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            guard.clipboard.clear_history();
        }
        "dismiss_notification" => {
            let target_id = id.ok_or_else(|| "Notification id required".to_string())?;
            if target_id.starts_with("pc-") {
                #[cfg(windows)]
                crate::platform::windows::pc_notifications::dismiss_pc_notification(&target_id);
            } else {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                guard.notifications.retain(|n| n.id != target_id);
                if let Some(tx) = guard.outbound_tx.as_ref() {
                    let _ = tx.send(BridgeMessage::NotificationDismiss { id: target_id });
                }
            }
        }
        "clear_notifications" => {
            let scope = text.as_deref().unwrap_or("all").trim().to_ascii_lowercase();
            if scope == "all" || scope == "pc" {
                #[cfg(windows)]
                crate::platform::windows::pc_notifications::clear_pc_notifications();
            }
            if scope == "all" || scope == "phone" {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let ids: Vec<String> = guard.notifications.iter().map(|n| n.id.clone()).collect();
                guard.notifications.clear();
                if let Some(tx) = guard.outbound_tx.as_ref() {
                    for nid in ids {
                        let _ = tx.send(BridgeMessage::NotificationDismiss { id: nid });
                    }
                }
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
        "gallery_clipboard" | "save_to_shelf" => {
            if act == "save_to_shelf" && !cfg.shelf_enabled {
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
            if guard.pending_gallery_fetches.pending(sgen, &target_id) {
                return Err("Photo already requested".into());
            }
            guard.pending_gallery_fetches.take_clip(sgen, &target_id);
            if act == "gallery_clipboard" {
                guard
                    .pending_gallery_fetches
                    .request_clip(sgen, target_id.clone());
            }
            guard
                .pending_gallery_fetches
                .insert(sgen, target_id.clone());
            if tx
                .send(BridgeMessage::GalleryFetchRequest {
                    id: target_id.clone(),
                })
                .is_err()
            {
                guard.pending_gallery_fetches.remove(sgen, &target_id);
                return Err("Failed to request photo".to_string());
            }
        }
        "cancel_file_beam" => {
            let cancel_res = {
                let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
                let phone_name = guard.connected_phone_name();
                let cancelled = guard.file_beams.cancel_transfer(
                    id.as_deref(),
                    "Cancelled by user",
                    &phone_name,
                );
                if let Some((ref tid, _)) = cancelled {
                    if let Some(tx) = guard.outbound_tx.as_ref() {
                        let _ = tx.send(BridgeMessage::FileBeamCancel {
                            transfer_id: tid.clone(),
                            reason: Some("Cancelled by user".into()),
                        });
                    }
                }
                cancelled
            };
            if let Some((_tid, progress)) = cancel_res {
                let _ = app.emit_to("notch", "phone:beam_progress", &progress);
            }
        }
        #[cfg(windows)]
        "notification_privacy" => crate::platform::windows::pc_notifications::open_privacy()?,
        "open_handoff_url" => {
            let raw_url = text.ok_or_else(|| "URL is required".to_string())?;
            crate::platform::launcher::open_url(continuity::handoff_link(&raw_url)?.as_str())?;
        }
        "copy_handoff_url" => {
            let raw_url = text.ok_or_else(|| "URL is required".to_string())?;
            let clean = continuity::handoff_link(&raw_url)
                .map_err(|r| format!("Blocked unsafe URL ({r})"))?;
            #[cfg(windows)]
            {
                crate::platform::windows::transfer::copy(&crate::clipboard::Content::Text(clean))?;
            }
            #[cfg(not(windows))]
            {
                let _ = clean;
            }
        }
        "ring_start" | "ring_stop" => {
            check_pairing_window(&window)?;
            let mut guard = bridge.inner.lock().unwrap_or_else(|e| e.into_inner());
            let op_id = guard.next_continuity_op_id("ring");
            let verb = if action == "ring_start" {
                "start"
            } else {
                "stop"
            };
            guard
                .outbound_tx
                .as_ref()
                .ok_or("Phone is not connected")?
                .send(BridgeMessage::RingPhone {
                    op_id: op_id.clone(),
                    action: verb.into(),
                })
                .map_err(|_| "Failed to send ring command")?;
            guard.pending_ring = Some(op_id);
            guard.ring_error = None;
        }
        _ => return Err(format!("Unsupported phone_bridge action: {action}")),
    }

    emit_state(&app, &bridge.inner);
    Ok(bridge.snapshot(cfg.phone_bridge_enabled, include_pairing))
}

#[tauri::command]
pub fn phone_bridge_qr_svg(window: WebviewWindow, payload: String) -> Result<String, String> {
    check_window(&window)?;
    let trimmed = payload.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("QR payload must be between 1 and 512 bytes".into());
    }
    qr::render_svg(trimmed)
}

#[tauri::command]
pub async fn phone_pick_save_folder(
    app: AppHandle,
    window: WebviewWindow,
    reset: Option<bool>,
) -> Result<Option<String>, String> {
    crate::preferences::settings_only(&window)?;
    let should_reset = reset.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || {
        let selected = if should_reset {
            String::new()
        } else {
            let picked = crate::preferences::on_main(&app, move |_| {
                crate::platform::dialog::pick(
                    &window,
                    crate::platform::dialog::Kind::PhoneSaveFolder,
                )
            })?;
            let Some(p) = picked else {
                return Ok(None);
            };
            let raw = p
                .to_str()
                .ok_or_else(|| "Choose a local folder with a valid path.".to_string())?;
            crate::settings::phone_fields::validate_phone_save_folder(raw)?;
            raw.to_string()
        };
        let value = selected.clone();
        crate::preferences::change(
            &app,
            move |s| {
                let mut n = s.clone();
                n.phone_save_folder_path = value;
                Ok(n)
            },
            None,
        )?;
        Ok(Some(selected))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn phone_open_save_folder(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    crate::preferences::settings_only(&window)?;
    let folder = crate::shelf::config(&app).phone_save_folder_path;
    let validated = crate::settings::phone_fields::validate_phone_save_folder(&folder)?;
    crate::platform::dialog::shell_open(&validated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    use gallery_store::{cleanup_removed_shelf_files, reserve_budget, write_gallery_noclobber};
    use pairing::OtpAttemptOutcome;
    use protocol::{
        FramePoll, WireFrame, MAX_CLIPBOARD_IMAGE_BYTES, MAX_PHONE_CLIPBOARD_ITEMS,
        MAX_PHONE_CLIPBOARD_RAM_BYTES, PROTOCOL_VERSION,
    };
    use session::{run_session_loop, SessionExit};
    use session_crypto::{
        compute_auth_proof, derive_session_keys, handshake_incoming_v2, handshake_outbound_v2,
        EncryptedFrameReader, IncomingHandshakeV2, PeerRole, SessionCipher,
    };
    use std::time::Duration;
    use std::{
        fs,
        io::Cursor,
        net::{TcpListener, TcpStream},
        sync::mpsc,
    };
    use transport::{
        backoff_duration, discovery_reply_json, try_connect_failover, BridgeStream,
        TransportConnector,
    };

    fn test_cipher(role: PeerRole) -> SessionCipher {
        let keys = derive_session_keys(
            "test-token-256-bit-0123456789abcdef0123456789",
            &[0x11u8; 32],
            &[0x22u8; 32],
        )
        .unwrap();
        SessionCipher::new(role, &keys)
    }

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
        ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String> {
            if self.wifi_ok {
                Ok((Box::new(DuplexMock::new(vec![])), test_cipher(PeerRole::Pc)))
            } else {
                Err("Wi-Fi off".into())
            }
        }
        fn try_bluetooth(
            &self,
            _: &PairingConfig,
            _: &PairedDevice,
        ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String> {
            if self.bt_ok {
                Ok((Box::new(DuplexMock::new(vec![])), test_cipher(PeerRole::Pc)))
            } else {
                Err("BT off".into())
            }
        }
        fn try_usb(
            &self,
            _: &PairingConfig,
            _: &PairedDevice,
        ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String> {
            if self.usb_ok {
                Ok((Box::new(DuplexMock::new(vec![])), test_cipher(PeerRole::Pc)))
            } else {
                Err("No USB cable".into())
            }
        }
    }

    #[test]
    fn encrypted_framing_json_binary_and_incremental_timeout_preservation() {
        let mut phone_cipher = test_cipher(PeerRole::Phone);
        let mut pc_cipher = test_cipher(PeerRole::Pc);

        let mut buf = Vec::new();
        let msg = BridgeMessage::Heartbeat {
            phone_name: "Pixel 9".into(),
            battery_pct: 84,
            charging: true,
            transport: TransportKind::Wifi,
        };
        phone_cipher.write_json_frame(&mut buf, &msg).unwrap();

        let mut slow = SlowChunkedStream {
            data: buf,
            pos: 0,
            step: 0,
            written: Vec::new(),
        };
        let mut reader = EncryptedFrameReader::new();
        let mut timeouts = 0;
        let frame = loop {
            match reader.poll(&mut slow, &mut pc_cipher).unwrap() {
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
        phone_cipher
            .write_binary_frame(&mut bin_buf, &hdr, &raw)
            .unwrap();
        let decoded_bin = pc_cipher.read_frame(&mut Cursor::new(bin_buf)).unwrap();
        assert_eq!(
            decoded_bin,
            WireFrame::Binary {
                header: hdr,
                payload: raw
            }
        );
    }

    #[test]
    fn v2_mutual_handshake_over_loopback_rejects_bad_token_and_plaintext_v1() {
        let token = "super-secret-256-bit-token-value-1234567890";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        // 1. Valid mutual v2 handshake (Phone connects -> PC) + encrypted frame exchange
        let token_srv = token.to_string();
        let srv = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let res =
                handshake_incoming_v2(&mut s, &token_srv, "pc-id-1", "MyPC", |_| None).unwrap();
            match res {
                IncomingHandshakeV2::Authenticated {
                    phone_name,
                    bt_mac,
                    mut cipher,
                    ..
                } => {
                    assert_eq!(phone_name, "Galaxy S24");
                    assert_eq!(bt_mac.as_deref(), Some("AA:BB:CC:DD:EE:FF"));
                    let msg = cipher.read_frame(&mut s).unwrap();
                    assert_eq!(msg, WireFrame::Json(BridgeMessage::Ping { ts: 42 }));
                    cipher
                        .write_json_frame(&mut s, &BridgeMessage::Pong { ts: 42 })
                        .unwrap();
                }
                _ => panic!("expected Authenticated"),
            }
        });

        let mut client = TcpStream::connect(addr).unwrap();
        let phone_nonce = [0x5Au8; 32];
        protocol::write_cleartext_json_frame(
            &mut client,
            &BridgeMessage::Hello {
                v: PROTOCOL_VERSION,
                device_id: "phone-id-1".into(),
                device_name: "Galaxy S24".into(),
                bt_mac: Some("AA:BB:CC:DD:EE:FF".into()),
                nonce_b64: URL_SAFE_NO_PAD.encode(phone_nonce),
            },
        )
        .unwrap();
        let (pc_id, pc_nonce) = match protocol::read_cleartext_frame(&mut client).unwrap() {
            WireFrame::Json(BridgeMessage::Hello {
                v,
                device_id,
                nonce_b64,
                ..
            }) => {
                assert_eq!(v, PROTOCOL_VERSION);
                let raw: [u8; 32] = URL_SAFE_NO_PAD
                    .decode(nonce_b64)
                    .unwrap()
                    .try_into()
                    .unwrap();
                (device_id, raw)
            }
            other => panic!("expected PC Hello, got {other:?}"),
        };
        let keys = derive_session_keys(token, &phone_nonce, &pc_nonce).unwrap();
        let phone_mac = compute_auth_proof(
            &keys.auth_key,
            PeerRole::Phone,
            &phone_nonce,
            &pc_nonce,
            "phone-id-1",
        )
        .unwrap();
        protocol::write_cleartext_json_frame(
            &mut client,
            &BridgeMessage::AuthProof {
                mac_b64: URL_SAFE_NO_PAD.encode(phone_mac),
            },
        )
        .unwrap();
        let expected_pc_mac = compute_auth_proof(
            &keys.auth_key,
            PeerRole::Pc,
            &phone_nonce,
            &pc_nonce,
            &pc_id,
        )
        .unwrap();
        match protocol::read_cleartext_frame(&mut client).unwrap() {
            WireFrame::Json(BridgeMessage::AuthProof { mac_b64 }) => {
                assert_eq!(URL_SAFE_NO_PAD.decode(mac_b64).unwrap(), expected_pc_mac);
            }
            other => panic!("expected PC AuthProof, got {other:?}"),
        }
        let mut phone_cipher = SessionCipher::new(PeerRole::Phone, &keys);
        phone_cipher
            .write_json_frame(&mut client, &BridgeMessage::Ping { ts: 42 })
            .unwrap();
        let reply = phone_cipher.read_frame(&mut client).unwrap();
        assert_eq!(reply, WireFrame::Json(BridgeMessage::Pong { ts: 42 }));
        srv.join().unwrap();

        // 2. Legacy v1 plaintext Hello (v: 1) must be rejected immediately (zero fallback).
        let mut v1_in = Vec::new();
        protocol::write_cleartext_json_frame(
            &mut v1_in,
            &BridgeMessage::Hello {
                v: 1,
                device_id: "old".into(),
                device_name: "Legacy".into(),
                bt_mac: None,
                nonce_b64: URL_SAFE_NO_PAD.encode([0u8; 32]),
            },
        )
        .unwrap();
        let mut mock_v1 = DuplexMock::new(v1_in);
        assert!(handshake_incoming_v2(&mut mock_v1, token, "pc-id-1", "MyPC", |_| None).is_err());

        // 3. Outbound PC -> Phone v2 handshake works symmetrically.
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let token_phone = token.to_string();
        let phone_srv = std::thread::spawn(move || {
            let (mut s, _) = listener2.accept().unwrap();
            let (pc_id, pc_nonce) = match protocol::read_cleartext_frame(&mut s).unwrap() {
                WireFrame::Json(BridgeMessage::Hello {
                    device_id,
                    nonce_b64,
                    ..
                }) => (
                    device_id,
                    URL_SAFE_NO_PAD
                        .decode(nonce_b64)
                        .unwrap()
                        .try_into()
                        .unwrap(),
                ),
                other => panic!("expected PC Hello, got {other:?}"),
            };
            let phone_nonce = [0x77u8; 32];
            protocol::write_cleartext_json_frame(
                &mut s,
                &BridgeMessage::Hello {
                    v: PROTOCOL_VERSION,
                    device_id: "phone-id-2".into(),
                    device_name: "Pixel".into(),
                    bt_mac: None,
                    nonce_b64: URL_SAFE_NO_PAD.encode(phone_nonce),
                },
            )
            .unwrap();
            let keys = derive_session_keys(&token_phone, &phone_nonce, &pc_nonce).unwrap();
            let expected_pc = compute_auth_proof(
                &keys.auth_key,
                PeerRole::Pc,
                &phone_nonce,
                &pc_nonce,
                &pc_id,
            )
            .unwrap();
            match protocol::read_cleartext_frame(&mut s).unwrap() {
                WireFrame::Json(BridgeMessage::AuthProof { mac_b64 }) => {
                    assert_eq!(URL_SAFE_NO_PAD.decode(mac_b64).unwrap(), expected_pc);
                }
                other => panic!("expected PC AuthProof, got {other:?}"),
            }
            let phone_mac = compute_auth_proof(
                &keys.auth_key,
                PeerRole::Phone,
                &phone_nonce,
                &pc_nonce,
                "phone-id-2",
            )
            .unwrap();
            protocol::write_cleartext_json_frame(
                &mut s,
                &BridgeMessage::AuthProof {
                    mac_b64: URL_SAFE_NO_PAD.encode(phone_mac),
                },
            )
            .unwrap();
        });
        let mut out_stream = TcpStream::connect(addr2).unwrap();
        assert!(handshake_outbound_v2(&mut out_stream, token, "pc-id-1", "MyPC").is_ok());
        phone_srv.join().unwrap();
    }

    #[test]
    fn dpapi_token_storage_and_legacy_plaintext_migration() {
        let dir = tempfile::tempdir().unwrap();
        let legacy_path = dir.path().join("phone_bridge.json");
        let legacy_token = "LegacyPlaintextToken_0123456789abcdef012345";
        fs::write(
            &legacy_path,
            serde_json::json!({
                "device_id": "legacy-pc-01",
                "token": legacy_token,
                "port": 47821,
                "adb_port": 47822,
                "paired": null
            })
            .to_string(),
        )
        .unwrap();

        let (cfg, path) = PairingConfig::load_or_create(dir.path());
        assert_eq!(cfg.token, legacy_token);
        assert_eq!(cfg.device_id, "legacy-pc-01");

        // On Windows, loading a legacy plaintext token transparently migrates it to DPAPI on disk.
        #[cfg(windows)]
        {
            let on_disk = fs::read_to_string(&path).unwrap();
            assert!(
                !on_disk.contains(legacy_token),
                "plaintext token must not remain on disk after DPAPI migration"
            );
            assert!(
                on_disk.contains("token_dpapi"),
                "migrated config must store DPAPI-sealed token"
            );
            let (reloaded, _) = PairingConfig::load_or_create(dir.path());
            assert_eq!(reloaded.token, legacy_token);
        }
    }

    #[test]
    fn otp_encrypted_handoff_five_attempt_lockout_and_discovery_v2() {
        let now = 1_700_000_000u64;
        let mut challenge = OtpChallenge::generate(now);
        assert_eq!(challenge.code.len(), 6);

        for expected_rem in [4u8, 3, 2, 1] {
            assert_eq!(
                challenge.verify_attempt(&|_| false, now + 1),
                OtpAttemptOutcome::Invalid {
                    remaining: expected_rem
                }
            );
        }
        assert_eq!(
            challenge.verify_attempt(&|_| false, now + 2),
            OtpAttemptOutcome::LockedOut
        );
        assert_eq!(
            challenge.verify_attempt(&|_| true, now + 3),
            OtpAttemptOutcome::LockedOut
        );

        assert!(serde_json::from_str::<BridgeMessage>(r#"{"type":"pair_otp_request","otp":"123456","phone_name":"Phone","phone_nonce_b64":""}"#).is_err());
        // Verify UDP v2 discovery beacon format
        let beacon: serde_json::Value = serde_json::from_slice(&discovery_reply_json(
            "Studio-PC",
            "pc-dev-1",
            47821,
            Some("AA:BB:CC:DD:EE:FF"),
            true,
        ))
        .unwrap();
        assert_eq!(beacon["v"], 2);
        assert_eq!(beacon["pc_name"], "Studio-PC");
        assert_eq!(beacon["bt_mac"], "AA:BB:CC:DD:EE:FF");
        assert_eq!(beacon["pairing_active"], true);
        assert!(beacon.get("token").is_none());
    }

    #[test]
    fn gallery_noclobber_pending_binding_and_bounded_disk_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let gallery_dir = dir.path().join("phone_gallery");
        let outside_file = dir.path().join("user_original.jpg");
        fs::write(&outside_file, b"keep-me").unwrap();

        let jpeg_a = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x01, 0x02];
        let jpeg_b = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x03, 0x04];

        let p1 = write_gallery_noclobber(&gallery_dir, "IMG_001.jpg", "jpg", &jpeg_a, 100).unwrap();
        let p2 = write_gallery_noclobber(&gallery_dir, "IMG_001.jpg", "jpg", &jpeg_b, 101).unwrap();
        assert_ne!(p1, p2);
        assert_eq!(fs::read(&p1).unwrap(), jpeg_a);
        assert_eq!(fs::read(&p2).unwrap(), jpeg_b);

        // Shelf cleanup deletes managed phone_gallery copy, never touching user-owned outside file.
        let removed =
            cleanup_removed_shelf_files(&gallery_dir, &[p1.clone(), outside_file.clone()]);
        assert_eq!(removed, 1);
        assert!(!p1.exists());
        assert!(
            outside_file.exists(),
            "user-owned file outside phone_gallery must never be touched"
        );

        // Enforce disk budget evicts oldest managed file when over cap while protecting newest.
        let big1 = write_gallery_noclobber(&gallery_dir, "old.jpg", "jpg", &vec![0xAA; 1024], 102)
            .unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let big2 = write_gallery_noclobber(&gallery_dir, "new.jpg", "jpg", &vec![0xBB; 1024], 103)
            .unwrap();
        let mut removed = Vec::new();
        reserve_budget(
            &gallery_dir,
            1200,
            0,
            std::slice::from_ref(&big2),
            &mut removed,
        )
        .unwrap();
        let evicted = removed.len();
        assert!(evicted >= 1);
        assert!(big2.exists());
        assert!(!big1.exists());

        // Pending request binding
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
        assert!(matches!(unsolicited, IncomingEffect::None));

        guard.pending_gallery_fetches.insert(1, "g1".into());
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
        assert!(matches!(
            accepted,
            IncomingEffect::SaveGalleryFile { ext: "jpg", .. }
        ));
    }

    #[test]
    fn notification_sync_prunes_offline_dismissed_entries() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let mut guard = bridge.inner.lock().unwrap();

        for id in ["n1", "n2", "n3"] {
            guard.apply_incoming(
                1,
                BridgeMessage::NotificationPost {
                    can_reply: true,
                    action_revision: Some(format!("revision-{id}")),
                    id: id.into(),
                    app: "Chat".into(),
                    title: "Msg".into(),
                    text: "Hello".into(),
                    timestamp: 100,
                    icon_b64: None,
                    accent_hex: None,
                },
                TransportKind::Wifi,
                false,
                true,
            );
        }
        assert_eq!(guard.notifications.len(), 3);

        // Phone reconnects and reports only "n2" is still active -> "n1" and "n3" are pruned.
        let eff = guard.apply_incoming(
            2,
            BridgeMessage::NotificationSync {
                active_ids: vec!["n2".into()],
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert!(matches!(eff, IncomingEffect::Updated));
        assert_eq!(guard.notifications.len(), 1);
        assert_eq!(guard.notifications[0].id, "n2");

        // Re-sending the same active_ids causes no churn.
        let eff2 = guard.apply_incoming(
            2,
            BridgeMessage::NotificationSync {
                active_ids: vec!["n2".into()],
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert!(matches!(eff2, IncomingEffect::None));
    }

    #[test]
    fn liveness_timeout_triggers_failover_and_clears_stale_battery() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let paired = PairedDevice {
            peer_device_id: "test".into(),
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
                battery_pct: Some(34),
                charging: false,
            };
            guard.transports.active = "wifi".into();
        }

        let mut silent: Box<dyn BridgeStream> = Box::new(HalfOpenSilentSocket {
            written: Vec::new(),
        });
        let mut cipher = test_cipher(PeerRole::Pc);
        let (_tx, rx) = mpsc::channel();
        let shutdown = AtomicBool::new(false);
        let exit = run_session_loop(
            &mut silent,
            &mut cipher,
            &rx,
            &shutdown,
            Duration::from_millis(20),
            Duration::from_millis(60),
            || true,
            |_| None,
        );
        assert_eq!(exit, SessionExit::LinkLost);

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
        assert!(snap.qr_svg.is_empty());
        assert!(snap.manual_code.is_empty());
        assert!(snap.otp.is_none());
    }

    #[test]
    fn reply_matching() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let mut state = bridge.inner.lock().unwrap();
        let (tx, rx) = mpsc::channel();
        state
            .pending_actions
            .insert(("reply-7".into(), "n1".into()), tx);
        for id in ["n2", "n1"] {
            state.apply_incoming(
                0,
                BridgeMessage::NotificationReplyAck {
                    op_id: "reply-7".into(),
                    id: id.into(),
                    ok: false,
                    reason: Some("expired".into()),
                },
                TransportKind::Wifi,
                false,
                true,
            );
            if id == "n2" {
                assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)))
            }
        }
        assert_eq!(rx.try_recv().unwrap(), Err("expired".into()));
    }
    #[test]
    fn stale_notification_revision_cannot_target_reused_id() {
        let n = PhoneNotification {
            id: "reused".into(), can_reply: true, action_revision: Some("rev-new".into()),
            app: "Chat".into(), title: String::new(), text: String::new(), timestamp: 1,
            icon_b64: None, accent_hex: None,
        };
        assert!(reply_revision_matches(std::slice::from_ref(&n), "reused", Some("rev-new")));
        assert!(!reply_revision_matches(std::slice::from_ref(&n), "reused", Some("rev-old")));
        assert!(!reply_revision_matches(std::slice::from_ref(&n), "reused", None));
        assert!(!reply_revision_matches(std::slice::from_ref(&n), "different", Some("rev-new")));
    }

    #[test]
    fn reply_wire() {
        let legacy:BridgeMessage=serde_json::from_value(serde_json::json!({"type":"notification_post","app":"Chat","id":"1","text":"Hello","title":"Sam","timestamp":1})).unwrap();
        assert!(matches!(
            legacy,
            BridgeMessage::NotificationPost {
                can_reply: false,
                ..
            }
        ));
        for raw in [
            serde_json::json!({"type":"notification_reply","id":"n","op_id":"r","text":"hello"}),
            serde_json::json!({"type":"notification_reply","id":"n","op_id":"r","text":"hello","action_revision":"rev-123"}),
            serde_json::json!({"type":"notification_reply_ack","id":"n","op_id":"r","ok":true}),
        ] {
            let msg: BridgeMessage = serde_json::from_value(raw.clone()).unwrap();
            assert_eq!(serde_json::to_value(msg).unwrap(), raw);
        }
    }
    #[test]
    fn session_generation_guard_and_clipboard_op_id_matching() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let (reply_tx, reply_rx) = mpsc::channel();
        bridge
            .inner
            .lock()
            .unwrap()
            .pending_actions
            .insert(("reply-1".into(), "n".into()), reply_tx);
        let gen_before = bridge.inner.lock().unwrap().session_generation;
        bridge.stop_workers(false);
        let mut guard = bridge.inner.lock().unwrap();
        let sgen = guard.session_generation;
        assert_ne!(sgen, gen_before);
        assert!(matches!(
            reply_rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));

        let (tx1, rx1) = mpsc::channel();
        let (tx2, rx2) = mpsc::channel();
        guard
            .clipboard
            .insert_pending_ack_for_test("clip-1".into(), tx1);
        guard
            .clipboard
            .insert_pending_ack_for_test("clip-2".into(), tx2);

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
        assert!(rx2.try_recv().is_err());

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
    fn qr_payload_and_three_tier_failover() {
        let cfg = PairingConfig::fresh();
        let payload = cfg.qr_payload(
            "Studio-PC".into(),
            vec!["192.168.1.42".into()],
            Some("11:22:33:44:55:66".into()),
        );
        assert_eq!(payload.v, PROTOCOL_VERSION);
        let svg = build_qr_svg(&payload).unwrap();
        assert!(svg.starts_with("<svg "));

        let paired = PairedDevice {
            peer_device_id: "test".into(),
            phone_name: "Test Phone".into(),
            phone_bt_mac: Some("AA:BB:CC:11:22:33".into()),
            last_ip: Some("192.168.1.99".into()),
            usb_serial: None,
            paired_at: 1,
        };
        let c1 = MockConnector {
            wifi_ok: true,
            bt_ok: true,
            usb_ok: true,
        };
        assert_eq!(
            try_connect_failover(&c1, &cfg, &paired)
                .unwrap()
                .0
                .transport,
            TransportKind::Wifi
        );
        let c2 = MockConnector {
            wifi_ok: false,
            bt_ok: true,
            usb_ok: true,
        };
        assert_eq!(
            try_connect_failover(&c2, &cfg, &paired)
                .unwrap()
                .0
                .transport,
            TransportKind::Bluetooth
        );
        let c3 = MockConnector {
            wifi_ok: false,
            bt_ok: false,
            usb_ok: true,
        };
        assert_eq!(
            try_connect_failover(&c3, &cfg, &paired)
                .unwrap()
                .0
                .transport,
            TransportKind::Usb
        );
        assert_eq!(backoff_duration(0), Duration::from_secs(3));
        assert_eq!(backoff_duration(1), Duration::from_secs(8));
        assert_eq!(backoff_duration(2), Duration::from_secs(15));
    }

    #[test]
    fn sensitive_latest_and_bounded_handoff_inbox() {
        let dir = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(dir.path());
        let mut state = bridge.inner.lock().unwrap();
        for (text, sensitive) in [("old", false), ("do not show", true)] {
            state.apply_incoming(
                1,
                BridgeMessage::ClipboardPush {
                    text: text.into(),
                    sensitive,
                    timestamp: 100,
                    op_id: None,
                },
                TransportKind::Wifi,
                false,
                true,
            );
        }
        let item = state.clipboard.last_clipboard.clone().unwrap();
        assert_eq!(item.preview(), "Sensitive phone clip");
        state.clipboard.remove_entry(&item.id);
        assert_eq!(state.clipboard.last_clipboard.as_ref().unwrap().text, "old");
        for i in 0..12 {
            let effect = state.apply_incoming(
                1,
                BridgeMessage::HandoffOpen {
                    op_id: i.to_string(),
                    url: format!("https://example.org/{i}"),
                    title: None,
                    source_app: None,
                    timestamp_sec: None,
                },
                TransportKind::Wifi,
                false,
                true,
            );
            assert!(matches!(effect, IncomingEffect::HandoffOpen { .. }));
        }
        state.connection = ConnectionState::Connecting { attempt: 1 };
        let inbox = state.snapshot(true, false).pending_handoffs;
        assert_eq!(inbox.len(), 10);
        assert_eq!(inbox[0]["op_id"], "11");
        assert_eq!(inbox[9]["op_id"], "2");
        let (tx, rx) = std::sync::mpsc::channel();
        state
            .pending_actions
            .insert(("reply-1".into(), "id".into()), tx);
        state.clear_session_data();
        assert!(matches!(
            rx.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
        assert!(state.pending_handoffs.is_empty());
    }

    #[test]
    fn corrupt_pairing_is_preserved() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("phone_bridge.json"), b"{broken").unwrap();
        let (config, path) = PairingConfig::load_or_create(dir.path());
        assert_eq!(
            std::fs::read(path.with_extension("json.corrupt")).unwrap(),
            b"{broken"
        );
        assert_eq!(PairingConfig::load_or_create(dir.path()).0, config);
    }

    #[test]
    fn requested_gallery_jpeg_heads_vault_and_replayed_link_stays_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(tmp.path());
        let mut state = bridge.inner.lock().unwrap();
        let link = BridgeMessage::ClipboardPush {
            text: "https://example.org".into(),
            timestamp: 100,
            sensitive: false,
            op_id: None,
        };
        state.apply_incoming(1, link.clone(), TransportKind::Wifi, false, true);
        state.pending_gallery_fetches.insert(1, "photo".into());
        state
            .pending_gallery_fetches
            .request_clip(1, "photo".into());
        let mut jpeg = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(2, 3)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let effect = state.apply_incoming(
            1,
            BridgeMessage::GalleryFetchResponse {
                id: "photo".into(),
                name: "test.jpg".into(),
                mime: "image/jpeg".into(),
                data_b64: B64_STD.encode(jpeg.into_inner()),
            },
            TransportKind::Wifi,
            false,
            true,
        );
        assert!(matches!(
            effect,
            IncomingEffect::ClipboardImage {
                auto_copy: false,
                ..
            }
        ));
        assert!(matches!(
            state.apply_incoming(1, link, TransportKind::Wifi, true, true),
            IncomingEffect::ClipboardReplay { .. }
        ));
        assert!(matches!(
            state.clipboard.find_for_paste(None),
            Some(PhoneClipboardEntry::Image {
                width: 2,
                height: 3,
                ..
            })
        ));
    }

    #[test]
    fn marked_sensitive_image_keeps_private_thumbnail_out_of_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(tmp.path());
        let mut state = bridge.inner.lock().unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(2, 3).write_to(&mut png, image::ImageFormat::Png).unwrap();
        let effect = state.apply_incoming_clipboard_image(
            &serde_json::json!({"type":"clipboard_image","op_id":"sensitive-image","timestamp":1,"sensitive":true}),
            png.into_inner(),
            true,
        );
        assert!(matches!(effect, IncomingEffect::ClipboardImage { sensitive:true, auto_copy:true, .. }));
        assert!(state.clipboard.last_clipboard.as_ref().unwrap().sensitive);
        assert!(matches!(state.clipboard.history.first(), Some(PhoneClipboardEntry::Image { sensitive:true, thumb_data_url, .. }) if thumb_data_url.is_empty()));
    }

    #[test]
    fn phone_clipboard_vault_text_image_validation_and_bounds() {
        let tmp = tempfile::tempdir().unwrap();
        let bridge = PhoneBridge::load(tmp.path());
        let mut guard = bridge.inner.lock().unwrap();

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
        guard.clipboard.push_entry(PhoneClipboardEntry::Text {
            id: "old".into(),
            text: "link".into(),
            timestamp: 1,
            sensitive: false,
            direction: "from_phone".into(),
        });
        let eff = guard.apply_incoming_clipboard_image(&hdr, raw_png, false);
        assert!(matches!(
            guard.clipboard.find_for_paste(None),
            Some(PhoneClipboardEntry::Image { .. })
        ));
        assert!(matches!(
            eff,
            IncomingEffect::ClipboardImage {
                auto_copy: false,
                ..
            }
        ));
        assert_eq!(guard.clipboard.history.len(), 2);

        let huge = vec![0x89u8; MAX_CLIPBOARD_IMAGE_BYTES + 1];
        assert!(validate_clipboard_image(&huge).is_none());

        for i in 0..25u64 {
            guard.apply_incoming(
                1,
                BridgeMessage::ClipboardPush {
                    sensitive: false,
                    text: format!("clip-{i}"),
                    timestamp: 300 + i,
                    op_id: Some(format!("op-{i}")),
                },
                TransportKind::Wifi,
                false,
                true,
            );
        }
        assert_eq!(guard.clipboard.history.len(), MAX_PHONE_CLIPBOARD_ITEMS);

        guard.clipboard.history.clear();
        for i in 0..5u64 {
            guard.clipboard.push_entry(PhoneClipboardEntry::Image {
                dib: None,
                id: format!("big-{i}"),
                mime: "image/png".into(),
                width: 100,
                height: 100,
                bytes: Arc::new(vec![1u8; 10 * 1024 * 1024]),
                thumb_data_url: String::new(),
                timestamp: 400 + i,
                source: "screenshot".into(),
                sensitive: false,
                direction: "from_phone".into(),
            });
        }
        let total_ram: usize = guard
            .clipboard
            .history
            .iter()
            .map(PhoneClipboardEntry::approx_bytes)
            .sum();
        assert!(total_ram <= MAX_PHONE_CLIPBOARD_RAM_BYTES);
        assert_eq!(guard.clipboard.history.len(), 3);
        assert_eq!(guard.clipboard.history[0].id(), "big-4");
    }
}
