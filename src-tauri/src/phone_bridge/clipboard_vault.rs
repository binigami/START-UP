//! Bounded Phone Clipboard Vault (max 20 items / 32 MiB RAM) for text + screenshots
//! and `op_id` ACK correlation for PC -> Phone clipboard pushes.

use super::protocol::{
    PhoneClipboardEntry, PhoneClipboardItem, MAX_CLIPBOARD_IMAGE_BYTES, MAX_PHONE_CLIPBOARD_ITEMS,
    MAX_PHONE_CLIPBOARD_RAM_BYTES,
};
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

pub const MAX_CLIPBOARD_BYTES: usize = 262_144;
pub const CLIPBOARD_ACK_TIMEOUT: Duration = Duration::from_millis(2500);

/// Validates PNG/JPEG magic bytes for `clipboard_image` (cap <= 12 MiB), decodes dimensions
/// with strict allocation limits, and produces a compact JPEG data-URL thumbnail.
pub fn validate_clipboard_image(bytes: &[u8]) -> Option<(&'static str, u32, u32, String)> {
    if bytes.is_empty() || bytes.len() > MAX_CLIPBOARD_IMAGE_BYTES {
        return None;
    }
    let (mime, fmt) =
        if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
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

pub fn looks_sensitive_clip(t: &str) -> bool {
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

#[derive(Debug, Default)]
pub struct ClipboardVault {
    pub last_clipboard: Option<PhoneClipboardItem>,
    pub history: Vec<PhoneClipboardEntry>,
    clip_seq: u64,
    op_seq: u64,
    pending_acks: HashMap<String, Sender<bool>>,
}

impl ClipboardVault {
    pub fn next_clip_id(&mut self) -> String {
        self.clip_seq = self.clip_seq.wrapping_add(1);
        format!("pclip-{}", self.clip_seq)
    }

    pub fn push_entry(&mut self, entry: PhoneClipboardEntry) {
        self.history.insert(0, entry);
        while self.history.len() > MAX_PHONE_CLIPBOARD_ITEMS {
            self.history.pop();
        }
        while self.history.len() > 1 {
            let total_ram: usize = self
                .history
                .iter()
                .map(PhoneClipboardEntry::approx_bytes)
                .sum();
            if total_ram <= MAX_PHONE_CLIPBOARD_RAM_BYTES {
                break;
            }
            self.history.pop();
        }
    }

    pub fn register_outbound_op(&mut self) -> (String, Receiver<bool>) {
        self.op_seq = self.op_seq.wrapping_add(1);
        let op_id = format!("clip-{}", self.op_seq);
        let (tx, rx) = mpsc::channel::<bool>();
        self.pending_acks.insert(op_id.clone(), tx);
        (op_id, rx)
    }

    #[cfg(test)]
    pub fn insert_pending_ack_for_test(&mut self, op_id: String, tx: Sender<bool>) {
        self.pending_acks.insert(op_id, tx);
    }

    pub fn cancel_outbound_op(&mut self, op_id: &str) {
        self.pending_acks.remove(op_id);
    }

    pub fn resolve_ack(&mut self, op_id: Option<String>, ok: bool) {
        if let Some(id) = op_id {
            if let Some(tx) = self.pending_acks.remove(&id) {
                let _ = tx.send(ok);
            }
        } else if self.pending_acks.len() == 1 {
            if let Some(key) = self.pending_acks.keys().next().cloned() {
                if let Some(tx) = self.pending_acks.remove(&key) {
                    let _ = tx.send(ok);
                }
            }
        }
    }

    pub fn fail_all_pending_acks(&mut self) {
        for (_, tx) in self.pending_acks.drain() {
            let _ = tx.send(false);
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.last_clipboard = None;
    }

    pub fn clear_all(&mut self) {
        self.clear_history();
        self.fail_all_pending_acks();
    }

    pub fn remove_entry(&mut self, target_id: &str) {
        self.history.retain(|e| e.id() != target_id);
        if self
            .last_clipboard
            .as_ref()
            .is_some_and(|item| item.id == target_id)
        {
            self.last_clipboard = self.history.first().map(|entry| match entry {
                PhoneClipboardEntry::Text {
                    id,
                    text,
                    timestamp,
                    sensitive,
                    direction,
                } => PhoneClipboardItem {
                    id: id.clone(),
                    text: text.clone(),
                    timestamp: *timestamp,
                    sensitive: *sensitive,
                    direction: direction.clone(),
                },
                PhoneClipboardEntry::Image {
                    id,
                    width,
                    height,
                    timestamp,
                    direction,
                    ..
                } => PhoneClipboardItem {
                    id: id.clone(),
                    text: format!("Image {width}x{height}"),
                    timestamp: *timestamp,
                    sensitive: false,
                    direction: direction.clone(),
                },
            });
        }
    }

    pub fn find_for_copy(&self, target_id: Option<&str>) -> Option<PhoneClipboardEntry> {
        if let Some(id) = target_id {
            self.history.iter().find(|e| e.id() == id).cloned()
        } else {
            self.history.first().cloned().or_else(|| {
                self.last_clipboard
                    .as_ref()
                    .map(|c| PhoneClipboardEntry::Text {
                        id: "latest".into(),
                        text: c.text.clone(),
                        timestamp: c.timestamp,
                        sensitive: c.sensitive,
                        direction: c.direction.clone(),
                    })
            })
        }
    }

    pub fn find_for_paste(&self, target_id: Option<&str>) -> Option<PhoneClipboardEntry> {
        if let Some(id) = target_id {
            self.history.iter().find(|e| e.id() == id).cloned()
        } else {
            self.history.first().cloned()
        }
    }
}

#[test]
fn item_and_memory_limits() {
    let mut v = ClipboardVault::default();
    for i in 0..22 {
        v.push_entry(PhoneClipboardEntry::Text {
            id: i.to_string(),
            text: "x".into(),
            timestamp: i,
            sensitive: false,
            direction: "in".into(),
        });
    }
    assert_eq!(v.history.len(), 20);
    let bytes = std::sync::Arc::new(vec![0; 16 * 1024 * 1024]);
    for i in 0..3 {
        v.push_entry(PhoneClipboardEntry::Image {
            id: i.to_string(),
            mime: "image/png".into(),
            width: 1,
            height: 1,
            bytes: bytes.clone(),
            thumb_data_url: String::new(),
            timestamp: i,
            source: "phone".into(),
            direction: "in".into(),
        });
    }
    assert_eq!(v.history.len(), 2);
}
