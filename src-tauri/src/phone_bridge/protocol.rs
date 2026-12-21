//! Length-prefixed JSON & binary wire framing for Start Up Phone Bridge (v1).
//! Shared identically across Wi-Fi/Hotspot TCP, Bluetooth RFCOMM, and USB ADB.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

pub const PROTOCOL_VERSION: u8 = 1;
pub const FRAME_KIND_JSON: u8 = 0x01;
pub const FRAME_KIND_BINARY: u8 = 0x02;
pub const MAX_JSON_FRAME_BYTES: usize = 512 * 1024;
pub const MAX_BINARY_FRAME_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_CLIPBOARD_IMAGE_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_PHONE_CLIPBOARD_ITEMS: usize = 20;
pub const MAX_PHONE_CLIPBOARD_RAM_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_ICON_DATA_URL_BYTES: usize = 24 * 1024;
pub const DEFAULT_GALLERY_LIMIT: u32 = 24;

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
    if bytes.len() == 7
        && bytes[0] == b'#'
        && bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
    {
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
        bytes: Vec<u8>,
        thumb_data_url: String,
        timestamp: u64,
        #[serde(default = "default_clipboard_source")]
        source: String,
        #[serde(default = "default_clipboard_direction")]
        direction: String,
    },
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
                ..
            } => bytes.len().saturating_add(thumb_data_url.len()),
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
    Auth {
        token: String,
        device_name: String,
        #[serde(default)]
        bt_mac: Option<String>,
        protocol_version: u8,
    },
    AuthOk {
        pc_name: String,
        protocol_version: u8,
    },
    AuthError {
        reason: String,
    },
    PairOtpRequest {
        otp: String,
        phone_name: String,
        #[serde(default)]
        bt_mac: Option<String>,
    },
    PairOtpResponse {
        ok: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pc_name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bt_mac: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bt_uuid: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        port: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        adb_port: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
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
    NotificationPost {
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

/// Constant-time byte comparison to prevent timing leaks when verifying pairing tokens.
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

pub fn write_json_frame<W: Write>(writer: &mut W, msg: &BridgeMessage) -> io::Result<()> {
    let body = serde_json::to_vec(msg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    if body.len() > MAX_JSON_FRAME_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "JSON frame exceeds maximum size",
        ));
    }
    let total_len = (1 + body.len()) as u32;
    writer.write_all(&total_len.to_be_bytes())?;
    writer.write_all(&[FRAME_KIND_JSON])?;
    writer.write_all(&body)?;
    writer.flush()
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn write_binary_frame<W: Write>(
    writer: &mut W,
    header: &serde_json::Value,
    payload: &[u8],
) -> io::Result<()> {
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
    writer.write_all(&(total as u32).to_be_bytes())?;
    writer.write_all(&[FRAME_KIND_BINARY])?;
    writer.write_all(&(hdr_bytes.len() as u32).to_be_bytes())?;
    writer.write_all(&hdr_bytes)?;
    writer.write_all(payload)?;
    writer.flush()
}

fn decode_frame_body(kind: u8, body: &[u8]) -> io::Result<WireFrame> {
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

/// Result of one incremental step on `FrameReader`.
#[derive(Debug, PartialEq, Eq)]
pub enum FramePoll {
    /// A full wire frame was assembled and decoded.
    Frame(WireFrame),
    /// Partial bytes were received (caller should refresh liveness and may flush pings/outbound).
    Progress,
    /// Socket read timed out / would block with zero new bytes (partial buffer preserved intact).
    WouldBlock,
}

/// Stateful incremental frame reader that preserves partial frame bytes across socket
/// read timeouts (`WouldBlock` / `TimedOut`) so slow transfers never lose framing sync.
#[derive(Debug, Default)]
pub struct FrameReader {
    len_buf: [u8; 4],
    len_pos: usize,
    total_len: Option<usize>,
    body_buf: Vec<u8>,
    body_pos: usize,
}

impl FrameReader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn poll<R: Read>(&mut self, reader: &mut R) -> io::Result<FramePoll> {
        const CHUNK_CAP: usize = 64 * 1024;

        // Stage 1: accumulate 4-byte big-endian total_len header.
        if self.total_len.is_none() {
            match reader.read(&mut self.len_buf[self.len_pos..]) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "Peer closed connection",
                    ));
                }
                Ok(n) => {
                    self.len_pos += n;
                    if self.len_pos < 4 {
                        return Ok(FramePoll::Progress);
                    }
                    let total_len = u32::from_be_bytes(self.len_buf) as usize;
                    if !(2..=MAX_BINARY_FRAME_BYTES).contains(&total_len) {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Frame length out of bounds",
                        ));
                    }
                    self.total_len = Some(total_len);
                    self.body_buf = vec![0u8; total_len];
                    self.body_pos = 0;
                    // Fall through to read first chunk of body if already buffered in OS socket.
                }
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                    return Ok(FramePoll::WouldBlock);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                    return Ok(FramePoll::WouldBlock);
                }
                Err(e) => return Err(e),
            }
        }

        // Stage 2: accumulate `[kind (1 byte)][payload (total_len - 1 bytes)]`.
        let total_len = self.total_len.expect("total_len set");
        let remaining = total_len - self.body_pos;
        let to_read = remaining.min(CHUNK_CAP);
        match reader.read(&mut self.body_buf[self.body_pos..self.body_pos + to_read]) {
            Ok(0) => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Peer closed connection mid-frame",
            )),
            Ok(n) => {
                self.body_pos += n;
                if self.body_pos == total_len {
                    let kind = self.body_buf[0];
                    let frame = decode_frame_body(kind, &self.body_buf[1..total_len])?;
                    self.len_pos = 0;
                    self.total_len = None;
                    self.body_buf.clear();
                    self.body_pos = 0;
                    Ok(FramePoll::Frame(frame))
                } else {
                    Ok(FramePoll::Progress)
                }
            }
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                Ok(FramePoll::WouldBlock)
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(FramePoll::WouldBlock),
            Err(e) => Err(e),
        }
    }
}

pub fn read_frame<R: Read>(reader: &mut R) -> io::Result<WireFrame> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let total_len = u32::from_be_bytes(len_buf) as usize;
    if !(2..=MAX_BINARY_FRAME_BYTES).contains(&total_len) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Frame length out of bounds",
        ));
    }

    let mut body = vec![0u8; total_len];
    reader.read_exact(&mut body)?;
    decode_frame_body(body[0], &body[1..])
}

/// Payload returned to the phone when a 6-digit OTP pairing handshake succeeds.
#[derive(Debug, Clone)]
pub struct OtpGrant {
    pub token: String,
    pub pc_name: String,
    pub bt_mac: Option<String>,
    pub bt_uuid: String,
    pub port: u16,
    pub adb_port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncomingHandshake {
    Authenticated {
        phone_name: String,
        bt_mac: Option<String>,
    },
    OtpPaired {
        phone_name: String,
        bt_mac: Option<String>,
    },
}

/// Performs server-side handshake on an incoming stream: accepts either an authenticated
/// `Auth` frame (with 256-bit shared token) or an unauthenticated `PairOtpRequest` frame
/// (when a 6-digit OTP challenge is active on the PC).
pub fn handshake_incoming<S: Read + Write, F>(
    stream: &mut S,
    expected_token: &str,
    pc_name: &str,
    mut try_otp: F,
) -> Result<IncomingHandshake, String>
where
    F: FnMut(&str) -> Option<OtpGrant>,
{
    let frame = read_frame(stream).map_err(|e| format!("Auth read failed: {e}"))?;
    match frame {
        WireFrame::Json(BridgeMessage::Auth {
            token,
            device_name,
            bt_mac,
            protocol_version,
        }) => {
            if protocol_version != PROTOCOL_VERSION {
                let _ = write_json_frame(
                    stream,
                    &BridgeMessage::AuthError {
                        reason: "Protocol version mismatch".into(),
                    },
                );
                return Err("Protocol version mismatch".into());
            }
            if !constant_time_eq(token.as_bytes(), expected_token.as_bytes()) {
                let _ = write_json_frame(
                    stream,
                    &BridgeMessage::AuthError {
                        reason: "Invalid pairing token".into(),
                    },
                );
                return Err("Invalid pairing token".into());
            }
            write_json_frame(
                stream,
                &BridgeMessage::AuthOk {
                    pc_name: pc_name.to_string(),
                    protocol_version: PROTOCOL_VERSION,
                },
            )
            .map_err(|e| format!("AuthOk write failed: {e}"))?;
            let clean_name = if device_name.trim().is_empty() {
                "Phone".to_string()
            } else {
                device_name.chars().take(64).collect()
            };
            Ok(IncomingHandshake::Authenticated {
                phone_name: clean_name,
                bt_mac,
            })
        }
        WireFrame::Json(BridgeMessage::PairOtpRequest {
            otp,
            phone_name,
            bt_mac,
        }) => {
            if let Some(grant) = try_otp(&otp) {
                write_json_frame(
                    stream,
                    &BridgeMessage::PairOtpResponse {
                        ok: true,
                        token: Some(grant.token),
                        pc_name: Some(grant.pc_name),
                        bt_mac: grant.bt_mac,
                        bt_uuid: Some(grant.bt_uuid),
                        port: Some(grant.port),
                        adb_port: Some(grant.adb_port),
                        reason: None,
                    },
                )
                .map_err(|e| format!("PairOtpResponse write failed: {e}"))?;
                let clean_name = if phone_name.trim().is_empty() {
                    "Phone".to_string()
                } else {
                    phone_name.chars().take(64).collect()
                };
                Ok(IncomingHandshake::OtpPaired {
                    phone_name: clean_name,
                    bt_mac,
                })
            } else {
                let _ = write_json_frame(
                    stream,
                    &BridgeMessage::PairOtpResponse {
                        ok: false,
                        token: None,
                        pc_name: None,
                        bt_mac: None,
                        bt_uuid: None,
                        port: None,
                        adb_port: None,
                        reason: Some("Invalid or expired 6-digit code".into()),
                    },
                );
                Err("Invalid or expired 6-digit OTP".into())
            }
        }
        _ => {
            let _ = write_json_frame(
                stream,
                &BridgeMessage::AuthError {
                    reason: "Authentication required".into(),
                },
            );
            Err("First frame must be Auth or PairOtpRequest".into())
        }
    }
}

/// Performs server-side authentication on an incoming stream before accepting any commands.
#[cfg_attr(not(test), allow(dead_code))]
pub fn authenticate_incoming<S: Read + Write>(
    stream: &mut S,
    expected_token: &str,
    pc_name: &str,
) -> Result<(String, Option<String>), String> {
    match handshake_incoming(stream, expected_token, pc_name, |_| None)? {
        IncomingHandshake::Authenticated { phone_name, bt_mac }
        | IncomingHandshake::OtpPaired { phone_name, bt_mac } => Ok((phone_name, bt_mac)),
    }
}

/// Performs client-side authentication on an outbound stream (e.g., PC -> Phone over BT/USB/LAN).
pub fn authenticate_outbound<S: Read + Write>(
    stream: &mut S,
    token: &str,
    pc_name: &str,
) -> Result<(), String> {
    write_json_frame(
        stream,
        &BridgeMessage::Auth {
            token: token.to_string(),
            device_name: pc_name.to_string(),
            bt_mac: None,
            protocol_version: PROTOCOL_VERSION,
        },
    )
    .map_err(|e| format!("Auth write failed: {e}"))?;

    match read_frame(stream).map_err(|e| format!("Auth reply failed: {e}"))? {
        WireFrame::Json(BridgeMessage::AuthOk { .. }) => Ok(()),
        WireFrame::Json(BridgeMessage::AuthError { reason }) => Err(reason),
        _ => Err("Unexpected auth response".into()),
    }
}
