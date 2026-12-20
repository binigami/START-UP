//! Length-prefixed JSON & binary wire framing for Start Up Phone Bridge (v1).
//! Shared identically across Wi-Fi/Hotspot TCP, Bluetooth RFCOMM, and USB ADB.

use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};

pub const PROTOCOL_VERSION: u8 = 1;
pub const FRAME_KIND_JSON: u8 = 0x01;
pub const FRAME_KIND_BINARY: u8 = 0x02;
pub const MAX_JSON_FRAME_BYTES: usize = 512 * 1024;
pub const MAX_BINARY_FRAME_BYTES: usize = 16 * 1024 * 1024;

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneClipboardItem {
    pub text: String,
    pub timestamp: u64,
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
    Heartbeat {
        phone_name: String,
        battery_pct: u8,
        charging: bool,
        transport: TransportKind,
    },
    ClipboardPush {
        text: String,
        timestamp: u64,
    },
    NotificationPost {
        id: String,
        app: String,
        title: String,
        text: String,
        timestamp: u64,
    },
    NotificationDismiss {
        id: String,
    },
    GalleryListRequest {
        limit: u8,
    },
    GalleryListResponse {
        items: Vec<GalleryThumb>,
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

    let mut kind_buf = [0u8; 1];
    reader.read_exact(&mut kind_buf)?;
    let payload_len = total_len - 1;

    match kind_buf[0] {
        FRAME_KIND_JSON => {
            if payload_len > MAX_JSON_FRAME_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "JSON frame exceeds limit",
                ));
            }
            let mut body = vec![0u8; payload_len];
            reader.read_exact(&mut body)?;
            let msg: BridgeMessage = serde_json::from_slice(&body)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
            Ok(WireFrame::Json(msg))
        }
        FRAME_KIND_BINARY => {
            if payload_len < 4 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Truncated binary header",
                ));
            }
            let mut hdr_len_buf = [0u8; 4];
            reader.read_exact(&mut hdr_len_buf)?;
            let hdr_len = u32::from_be_bytes(hdr_len_buf) as usize;
            if hdr_len > MAX_JSON_FRAME_BYTES || hdr_len + 4 > payload_len {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid binary header length",
                ));
            }
            let mut hdr_bytes = vec![0u8; hdr_len];
            reader.read_exact(&mut hdr_bytes)?;
            let header: serde_json::Value = serde_json::from_slice(&hdr_bytes)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
            let bin_len = payload_len - 4 - hdr_len;
            let mut payload = vec![0u8; bin_len];
            reader.read_exact(&mut payload)?;
            Ok(WireFrame::Binary { header, payload })
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unknown wire frame kind",
        )),
    }
}

/// Performs server-side authentication on an incoming stream before accepting any commands.
pub fn authenticate_incoming<S: Read + Write>(
    stream: &mut S,
    expected_token: &str,
    pc_name: &str,
) -> Result<(String, Option<String>), String> {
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
            Ok((clean_name, bt_mac))
        }
        _ => {
            let _ = write_json_frame(
                stream,
                &BridgeMessage::AuthError {
                    reason: "Authentication required".into(),
                },
            );
            Err("First frame must be Auth".into())
        }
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
