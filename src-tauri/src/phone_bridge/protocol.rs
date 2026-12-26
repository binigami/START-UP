//! Length-prefixed JSON & binary wire framing for Start Up Phone Bridge (v2).
//! Shared identically across Wi-Fi/Hotspot TCP, Bluetooth RFCOMM, and USB ADB.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

pub const PROTOCOL_VERSION: u8 = 2;
pub const FRAME_KIND_JSON: u8 = 0x01;
pub const FRAME_KIND_BINARY: u8 = 0x02;
pub const MAX_JSON_FRAME_BYTES: usize = 512 * 1024;
pub const MAX_BINARY_FRAME_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_CLIPBOARD_IMAGE_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_PHONE_CLIPBOARD_ITEMS: usize = 20;
pub const MAX_PHONE_CLIPBOARD_RAM_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_ICON_DATA_URL_BYTES: usize = 24 * 1024;
pub const DEFAULT_GALLERY_LIMIT: u32 = 24;
pub const MAX_FILE_BEAM_BYTES: u64 = 100 * 1024 * 1024;
pub const FILE_BEAM_CHUNK_BYTES: usize = 256 * 1024;
pub const MAX_HANDOFF_URL_LEN: usize = 2048;

fn default_gallery_limit() -> u32 {
    DEFAULT_GALLERY_LIMIT
}

fn default_clipboard_direction() -> String {
    "from_phone".into()
}

fn default_clipboard_source() -> String {
    "clipboard".into()
}

/// Strictly sanitizes an optional notification app icon to a CSP-safe `data:image/(png|webp);base64,...`
/// URL capped at 24 KiB (`img-src 'self' data:`). Rejects SVG, external URLs, and oversized payloads.
pub fn sanitize_icon_data_url(raw: Option<String>) -> Option<String> {
    let s = raw?.trim().to_string();
    if s.is_empty() || s.len() > MAX_ICON_DATA_URL_BYTES {
        return None;
    }
    if s.contains('<') || s.contains('>') || s.contains('"') || s.contains('\'') {
        return None;
    }
    let normalized = if let Some(rest) = s
        .strip_prefix("data:image/png;base64,")
        .or_else(|| s.strip_prefix("data:image/webp;base64,"))
    {
        if rest.is_empty()
            || !rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
        {
            return None;
        }
        s
    } else if s
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        let prefixed = format!("data:image/png;base64,{s}");
        if prefixed.len() > MAX_ICON_DATA_URL_BYTES {
            return None;
        }
        prefixed
    } else {
        return None;
    };
    Some(normalized)
}

/// Strictly validates an optional `#RRGGBB` hex brand accent color.
pub fn sanitize_accent_hex(raw: Option<String>) -> Option<String> {
    let s = raw?.trim().to_string();
    let bytes = s.as_bytes();
    if bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|b| b.is_ascii_hexdigit()) {
        Some(s)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransportKind {
    Wifi,
    Bluetooth,
    Usb,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneNotification {
    #[serde(default)]
    pub can_reply: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_revision: Option<String>,
    pub id: String,
    pub app: String,
    pub title: String,
    pub text: String,
    pub timestamp: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent_hex: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneClipboardItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub sensitive: bool,
    pub text: String,
    pub timestamp: u64,
    #[serde(default = "default_clipboard_direction")]
    pub direction: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhoneClipboardEntry {
    Text {
        id: String,
        text: String,
        timestamp: u64,
        #[serde(default)]
        sensitive: bool,
        #[serde(default = "default_clipboard_direction")]
        direction: String,
    },
    Image {
        id: String,
        mime: String,
        width: u32,
        height: u32,
        #[serde(skip)]
        bytes: std::sync::Arc<Vec<u8>>,
        #[serde(skip)]
        dib: Option<std::sync::Arc<Vec<u8>>>,
        thumb_data_url: String,
        timestamp: u64,
        #[serde(default = "default_clipboard_source")]
        source: String,
        #[serde(default)]
        sensitive: bool,
        #[serde(default = "default_clipboard_direction")]
        direction: String,
    },
}

impl PhoneClipboardItem {
    pub fn preview(&self) -> String {
        if self.sensitive {
            "Sensitive phone clip".into()
        } else {
            self.text.trim().chars().take(48).collect()
        }
    }
}
impl PhoneClipboardEntry {
    pub fn id(&self) -> &str {
        match self {
            Self::Text { id, .. } | Self::Image { id, .. } => id,
        }
    }

    pub fn approx_bytes(&self) -> usize {
        match self {
            Self::Text { text, .. } => text.len(),
            Self::Image {
                bytes,
                thumb_data_url,
                dib,
                ..
            } => bytes.len().saturating_add(thumb_data_url.len()).saturating_add(dib.as_ref().map_or(0, |d| d.len())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryThumb {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub timestamp: u64,
    /// Data URL (`data:image/jpeg;base64,...`) or raw base64 thumbnail bytes.
    pub thumb_data_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BridgeMessage {
    // Internal outbound queue only. Images travel as encrypted binary frames.
    #[serde(skip)]
    LocalImage {
        bytes: Vec<u8>,
        width: u32,
        height: u32,
        seq: u32,
        timestamp: u64,
    },
    /// v2 cleartext handshake hello (first frame exchanged in both directions).
    Hello {
        v: u8,
        device_id: String,
        device_name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bt_mac: Option<String>,
        nonce_b64: String,
    },
    /// v2 mutual HMAC-SHA256 authentication proof.
    AuthProof {
        mac_b64: String,
    },
    AuthError {
        reason: String,
    },
    PairOtpInit {
        v: u8,
        device_id: String,
        device_name: String,
        phone_pub_b64: String,
        phone_nonce_b64: String,
    },
    PairOtpChallenge {
        v: u8,
        pc_device_id: String,
        pc_name: String,
        pc_pub_b64: String,
        pc_nonce_b64: String,
    },
    PairOtpVerify {
        proof_b64: String,
    },
    PairOtpResponse {
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        sealed_token_b64: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        nonce_b64: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        pc_proof_b64: Option<String>,
    },
    Ping {
        ts: u64,
    },
    Pong {
        ts: u64,
    },
    VerifyBtRequest,
    VerifyBtResponse {
        bt_ready: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pc_bt_mac: Option<String>,
    },
    Heartbeat {
        phone_name: String,
        battery_pct: u8,
        charging: bool,
        transport: TransportKind,
    },
    ClipboardPush {
        #[serde(default)]
        sensitive: bool,
        text: String,
        timestamp: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        op_id: Option<String>,
    },
    ClipboardAck {
        ok: bool,
        timestamp: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        op_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        status: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preview: Option<String>,
    },
    NotificationReply {
        op_id: String,
        id: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action_revision: Option<String>,
    },
    NotificationReplyAck {
        op_id: String,
        id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    PhoneAction {
        op_id: String,
        action: String,
        target: String,
    },
    PhoneActionAck {
        op_id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    NotificationPost {
        #[serde(default)]
        can_reply: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action_revision: Option<String>,
        id: String,
        app: String,
        title: String,
        text: String,
        timestamp: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon_b64: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        accent_hex: Option<String>,
    },
    NotificationDismiss {
        id: String,
    },
    /// Sent by phone on reconnect so PC prunes any cached notifications dismissed while offline.
    NotificationSync {
        active_ids: Vec<String>,
    },
    GalleryListRequest {
        #[serde(default)]
        offset: u32,
        #[serde(default = "default_gallery_limit")]
        limit: u32,
    },
    GalleryListResponse {
        items: Vec<GalleryThumb>,
        #[serde(default)]
        has_more: bool,
        #[serde(default)]
        offset: u32,
    },
    GalleryFetchRequest {
        id: String,
    },
    GalleryFetchResponse {
        id: String,
        name: String,
        mime: String,
        data_b64: String,
    },
    /// Chunked File Beam (PC -> Phone): announces file metadata before streaming <= 256 KiB binary chunks.
    FileBeamStart {
        transfer_id: String,
        name: String,
        mime: String,
        total_bytes: u64,
        total_chunks: u32,
    },
    /// Chunked File Beam (Phone -> PC): sent after verifying total bytes & saving to Downloads/StartUp.
    FileBeamAck {
        transfer_id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        saved_path: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Chunked File Beam (bidirectional): cancels an in-flight transfer.
    FileBeamCancel {
        transfer_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Link & Video Handoff (Phone -> PC or PC -> Phone): strictly http:// or https:// URLs.
    HandoffOpen {
        op_id: String,
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_app: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        timestamp_sec: Option<u64>,
    },
    /// Link & Video Handoff acknowledgement.
    HandoffAck {
        op_id: String,
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Incoming Call State (Phone -> PC): "ringing" | "active" | "ended".
    CallState {
        state: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caller_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        number_hint: Option<String>,
        timestamp: u64,
    },
    /// Ring My Phone command (PC -> Phone): action is "start" | "stop".
    RingPhone {
        op_id: String,
        action: String,
    },
    /// Ring My Phone acknowledgement (Phone -> PC).
    RingPhoneAck {
        op_id: String,
        ringing: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Unpair,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireFrame {
    Json(BridgeMessage),
    Binary {
        header: serde_json::Value,
        payload: Vec<u8>,
    },
}

/// Constant-time byte comparison to prevent timing leaks when verifying secrets/MACs.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn encode_json_body(msg: &BridgeMessage) -> io::Result<Vec<u8>> {
    let body = serde_json::to_vec(msg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    if body.len() > MAX_JSON_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "JSON frame exceeds maximum size",
        ));
    }
    let mut out = Vec::with_capacity(1 + body.len());
    out.push(FRAME_KIND_JSON);
    out.extend_from_slice(&body);
    Ok(out)
}

pub fn encode_binary_body(header: &serde_json::Value, payload: &[u8]) -> io::Result<Vec<u8>> {
    let hdr_bytes = serde_json::to_vec(header)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    let total = 1usize
        .saturating_add(4)
        .saturating_add(hdr_bytes.len())
        .saturating_add(payload.len());
    if total > MAX_BINARY_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Binary frame exceeds 16 MiB cap",
        ));
    }
    let mut out = Vec::with_capacity(total);
    out.push(FRAME_KIND_BINARY);
    out.extend_from_slice(&(hdr_bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(&hdr_bytes);
    out.extend_from_slice(payload);
    Ok(out)
}

/// Writes a cleartext length-prefixed JSON frame (used for v2 authentication and v3 enrollment).
pub fn write_cleartext_json_frame<W: Write>(writer: &mut W, msg: &BridgeMessage) -> io::Result<()> {
    let inner = encode_json_body(msg)?;
    let total_len = inner.len() as u32;
    writer.write_all(&total_len.to_be_bytes())?;
    writer.write_all(&inner)?;
    writer.flush()
}

/// Decodes an inner frame body (`[kind (1B)][payload]`) into a `WireFrame`.
pub fn decode_frame_body(kind: u8, body: &[u8]) -> io::Result<WireFrame> {
    match kind {
        FRAME_KIND_JSON => {
            if body.len() > MAX_JSON_FRAME_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "JSON frame exceeds limit",
                ));
            }
            let msg: BridgeMessage = serde_json::from_slice(body)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
            Ok(WireFrame::Json(msg))
        }
        FRAME_KIND_BINARY => {
            if body.len() < 4 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Truncated binary header",
                ));
            }
            let hdr_len = u32::from_be_bytes([body[0], body[1], body[2], body[3]]) as usize;
            if hdr_len > MAX_JSON_FRAME_BYTES || hdr_len + 4 > body.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid binary header length",
                ));
            }
            let header: serde_json::Value = serde_json::from_slice(&body[4..4 + hdr_len])
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
            let payload = body[4 + hdr_len..].to_vec();
            Ok(WireFrame::Binary { header, payload })
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unknown wire frame kind",
        )),
    }
}

/// Reads a single cleartext frame (used for v2 authentication and v3 enrollment).
pub fn read_cleartext_frame<R: Read>(reader: &mut R) -> io::Result<WireFrame> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let total_len = u32::from_be_bytes(len_buf) as usize;
    if !(2..=MAX_JSON_FRAME_BYTES + 1).contains(&total_len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Handshake frame length out of bounds",
        ));
    }
    let mut body = vec![0u8; total_len];
    reader.read_exact(&mut body)?;
    decode_frame_body(body[0], &body[1..])
}

/// Result of one incremental step on `EncryptedFrameReader`.
#[derive(Debug, PartialEq, Eq)]
pub enum FramePoll {
    /// A full encrypted wire frame was authenticated, decrypted, and decoded.
    Frame(WireFrame),
    /// Partial bytes were received (caller should refresh liveness and may flush pings/outbound).
    Progress,
    /// Socket read timed out / would block with zero new bytes (partial buffer preserved intact).
    WouldBlock,
}
