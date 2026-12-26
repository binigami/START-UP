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

pub struct ValidatedImage {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub thumb: String,
    pub dib: Option<std::sync::Arc<Vec<u8>>>,
}

/// Validates PNG/JPEG magic bytes for `clipboard_image` (cap <= 12 MiB), decodes dimensions
/// with strict allocation limits, and produces a compact JPEG data-URL thumbnail.
pub fn validate_clipboard_image(bytes: &[u8]) -> Option<ValidatedImage> {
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
    #[cfg(windows)]
    let dib = Some(std::sync::Arc::new(
        crate::platform::windows::transfer::to_dib(img),
    ));
    #[cfg(not(windows))]
    let dib = None;
    Some(ValidatedImage {
        mime,
        width: w,
        height: h,
        thumb,
        dib,
    })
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
    pub sync: SyncState,
    pub last_clipboard: Option<PhoneClipboardItem>,
    pub history: Vec<PhoneClipboardEntry>,
    clip_seq: u64,
    op_seq: u64,
    pending_acks: HashMap<String, Sender<bool>>,
}

#[derive(Debug, Default)]
pub struct SyncState {
    last_applied_hash: String,
    last_applied_seq: Option<u32>,
    // Modern peers supply a unique op_id; legacy messages fall back to hash + timestamp.
    seen: std::collections::VecDeque<(Option<String>, String, u64)>,
}
impl SyncState {
    // Do not confuse a repeated *value* with a replay of the same operation.
    pub fn receive(&mut self, hash: &str, ts: u64, op_id: Option<&str>, unified: bool) -> Option<bool> {
        let op_id = op_id.filter(|id| !id.is_empty() && id.len() <= 128);
        if self.seen.iter().any(|(old_id, old_hash, old_ts)| match op_id {
            Some(id) => old_id.as_deref() == Some(id) && old_hash == hash,
            None => old_id.is_none() && old_hash == hash && ts <= *old_ts,
        }) {
            return None;
        }
        self.seen.push_back((op_id.map(str::to_owned), hash.into(), ts));
        if self.seen.len() > 128 {
            self.seen.pop_front();
        }
        Some(unified)
    }
    pub fn applied(&mut self, hash: String, seq: u32) {
        self.last_applied_hash = hash;
        self.last_applied_seq = Some(seq);
    }
    pub fn pc(&mut self, hash: String, seq: u32) -> bool {
        // The watcher already filters our exact Windows sequence and burst duplicates.
        let new = self.last_applied_seq != Some(seq) && self.last_applied_hash != hash;
        self.applied(hash, seq);
        new
    }
}
#[test]
fn separate_keeps_pc_unchanged() {
    let mut s = SyncState::default();
    s.applied("pc".into(), 7);
    for hash in ["text", "screenshot"] {
        assert_eq!(s.receive(hash, 1, None, false), Some(false));
    }
    assert_eq!(s.last_applied_seq, Some(7));
    assert_eq!(s.last_applied_hash, "pc");
}
#[test]
fn reconnect_cannot_reapply_old_link_but_fresh_repeat_is_valid() {
    let mut s = SyncState::default();
    assert_eq!(s.receive("link", 2, Some("op1"), true), Some(true));
    s.applied("link".into(), 10);
    assert!(s.pc("pc".into(), 11));
    assert_eq!(s.receive("link", 2, Some("op1"), true), None);
    assert_eq!(s.receive("link", 4, Some("op2"), true), Some(true));
}
#[test]
fn unified_newest_wins_once() {
    let mut s = SyncState::default();
    assert_eq!(s.receive("a", 1, None, true), Some(true));
    s.applied("a".into(), 10);
    assert!(!s.pc("a".into(), 10));
    assert!(s.pc("b".into(), 11));
    assert!(!s.pc("b".into(), 12));
    assert_eq!(s.receive("c", 2, None, true), Some(true));
    s.applied("c".into(), 13);
    assert_eq!(s.receive("a", 1, None, true), None);
    assert_eq!(s.receive("a", 3, None, true), Some(true));
}
impl ClipboardVault {
    pub fn next_clip_id(&mut self) -> String {
        self.clip_seq = self.clip_seq.wrapping_add(1);
        format!("pclip-{}", self.clip_seq)
    }

    pub fn push_entry(&mut self, entry: PhoneClipboardEntry) {
        // Keep only the newest decoded bitmap. Older entries retain their compressed originals.
        if let Some(PhoneClipboardEntry::Image { dib, .. }) = self.history.first_mut() {
            *dib = None;
        }
        let mut entry = entry;
        if entry.approx_bytes() > MAX_PHONE_CLIPBOARD_RAM_BYTES {
            if let PhoneClipboardEntry::Image { dib, .. } = &mut entry {
                *dib = None;
            }
        }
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
        self.sync = SyncState::default();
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
                    sensitive,
                    ..
                } => PhoneClipboardItem {
                    id: id.clone(),
                    text: format!("Image {width}x{height}"),
                    timestamp: *timestamp,
                    sensitive: *sensitive,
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
            dib: None,
            id: i.to_string(),
            mime: "image/png".into(),
            width: 1,
            height: 1,
            bytes: bytes.clone(),
            thumb_data_url: String::new(),
            timestamp: i,
            source: "phone".into(),
            sensitive: false,
            direction: "in".into(),
        });
    }
    assert_eq!(v.history.len(), 2);
}
