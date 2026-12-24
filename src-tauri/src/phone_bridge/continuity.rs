//! Wave 3 Magic Continuity: Chunked File Beam (PC -> Phone), Safe Link/Video Handoff,
//! Incoming Call Auto-Pause state machine, and Ring My Phone helpers.

use super::protocol::{
    BridgeMessage, FILE_BEAM_CHUNK_BYTES, MAX_FILE_BEAM_BYTES, MAX_HANDOFF_URL_LEN,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

/// Returns true only for windows permitted to trigger pairing, unpair, or Ring My Phone.
pub fn is_privileged_phone_window(label: &str) -> bool {
    matches!(label, "notch" | "settings")
}

/// Computes the exact chunk count for a file of `total_bytes` using `FILE_BEAM_CHUNK_BYTES`.
pub fn compute_beam_chunks(total_bytes: u64) -> Result<u32, String> {
    if total_bytes == 0 {
        return Err("Cannot send an empty (0-byte) file to phone.".into());
    }
    if total_bytes > MAX_FILE_BEAM_BYTES {
        return Err("File exceeds the 100 MiB Phone Beam limit.".into());
    }
    let chunk = FILE_BEAM_CHUNK_BYTES as u64;
    let chunks = total_bytes.div_ceil(chunk);
    u32::try_from(chunks).map_err(|_| "File chunk count overflow.".to_string())
}

/// Guesses a clean MIME type from a file extension for File Beam metadata.
pub fn guess_mime_from_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("bmp") => "image/bmp",
        Some("heic" | "heif") => "image/heic",
        Some("mp4" | "m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("mkv") => "video/x-matroska",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("m4a") => "audio/mp4",
        Some("pdf") => "application/pdf",
        Some("txt" | "md" | "log") => "text/plain",
        Some("json") => "application/json",
        Some("csv") => "text/csv",
        Some("zip") => "application/zip",
        Some("7z") => "application/x-7z-compressed",
        Some("apk") => "application/vnd.android.package-archive",
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("xlsx") => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        Some("pptx") => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

/// Validates a local dropped file path for File Beam:
/// - Must pass the local non-reparse path guard (`pickers::local_path`).
/// - Must be an existing regular file (rejects directories).
/// - Must be `1..=100 MiB`.
pub fn validate_beam_file(path: &Path) -> Result<(String, String, u64, u32), String> {
    crate::conversion::pickers::local_path(path)?;
    let meta = fs::metadata(path).map_err(|_| "Dropped file could not be accessed.".to_string())?;
    if !meta.is_file() {
        return Err("Folders cannot be beamed — drop files instead.".into());
    }
    let total_bytes = meta.len();
    let total_chunks = compute_beam_chunks(total_bytes)?;
    let raw_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Dropped file has an invalid filename.".to_string())?;
    let safe_name: String = raw_name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\' | '\0'))
        .take(180)
        .collect();
    if safe_name.is_empty() {
        return Err("Dropped file has an invalid filename.".into());
    }
    let mime = guess_mime_from_path(path).to_string();
    Ok((safe_name, mime, total_bytes, total_chunks))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileBeamProgress {
    pub transfer_id: String,
    pub name: String,
    pub sent_bytes: u64,
    pub total_bytes: u64,
    pub pct: u8,
    /// `"sending" | "sent" | "failed" | "cancelled"`
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl FileBeamProgress {
    fn pct_of(sent: u64, total: u64) -> u8 {
        if total == 0 {
            return 0;
        }
        ((sent.saturating_mul(100)) / total).min(100) as u8
    }
}

#[derive(Debug, Clone)]
pub struct QueuedBeamFile {
    peer: String,
    generation: u64,
    modified: SystemTime,
    pub transfer_id: String,
    pub path: PathBuf,
    pub name: String,
    pub mime: String,
    pub total_bytes: u64,
    pub total_chunks: u32,
}

#[derive(Debug)]
pub struct ActiveBeam {
    peer: String,
    generation: u64,
    modified: SystemTime,
    deadline: Option<Instant>,
    pub transfer_id: String,
    pub name: String,
    pub mime: String,
    pub total_bytes: u64,
    pub total_chunks: u32,
    pub next_chunk_index: u32,
    pub sent_bytes: u64,
    pub started_sent: bool,
    pub waiting_ack: bool,
    file: File,
}

#[derive(Debug)]
pub enum BeamWireStep {
    Start {
        msg: BridgeMessage,
        progress: FileBeamProgress,
    },
    Chunk {
        header: serde_json::Value,
        payload: Vec<u8>,
        progress: FileBeamProgress,
    },
    Failed {
        cancel_msg: Option<BridgeMessage>,
        progress: FileBeamProgress,
    },
}

#[derive(Debug, Default)]
pub struct FileBeamQueue {
    seq: u64,
    queue: VecDeque<QueuedBeamFile>,
    active: Option<ActiveBeam>,
}

impl FileBeamQueue {
    pub fn next_transfer_id(&mut self) -> String {
        self.seq = self.seq.wrapping_add(1).max(1);
        format!("beam-{}", self.seq)
    }

    pub fn enqueue_paths(
        &mut self,
        paths: &[PathBuf],
        peer: &str,
        generation: u64,
    ) -> Result<Vec<QueuedBeamFile>, String> {
        if peer.is_empty() {
            return Err("Missing paired device identity".into());
        }
        if paths.is_empty() {
            return Err("No files provided for Phone Beam.".into());
        }
        let mut validated = Vec::with_capacity(paths.len());
        for p in paths {
            let (name, mime, total_bytes, total_chunks) = validate_beam_file(p)?;
            let modified = fs::metadata(p)
                .and_then(|m| m.modified())
                .map_err(|e| e.to_string())?;
            validated.push((p.clone(), name, mime, total_bytes, total_chunks, modified));
        }
        let mut queued = Vec::with_capacity(validated.len());
        for (path, name, mime, total_bytes, total_chunks, modified) in validated {
            let transfer_id = self.next_transfer_id();
            let item = QueuedBeamFile {
                peer: peer.into(),
                generation,
                modified,
                transfer_id,
                path,
                name,
                mime,
                total_bytes,
                total_chunks,
            };
            self.queue.push_back(item.clone());
            queued.push(item);
        }
        Ok(queued)
    }

    /// True if there is a start frame or chunk immediately ready to write to the socket.
    pub fn has_ready_work(&self) -> bool {
        if let Some(ref act) = self.active {
            !act.waiting_ack
        } else {
            !self.queue.is_empty()
        }
    }

    #[cfg(test)]
    pub fn active_transfer_id(&self) -> Option<&str> {
        self.active.as_ref().map(|a| a.transfer_id.as_str())
    }

    /// Pulls the next bounded wire step (either `FileBeamStart` or one `<= 256 KiB` chunk).
    pub fn next_step(
        &mut self,
        phone_name: &str,
        peer: &str,
        generation: u64,
    ) -> Option<BeamWireStep> {
        if self.active.is_none() {
            let next = self.queue.pop_front()?;
            let opened = if (next.peer.as_str(), next.generation) != (peer, generation) {
                Err(std::io::Error::other("Beam revoked"))
            } else {
                File::open(&next.path).and_then(|file| {
                    let meta = file.metadata()?;
                    if meta.len() != next.total_bytes
                        || meta.modified()? != next.modified
                        || !meta.is_file()
                    {
                        return Err(std::io::Error::other("Source changed"));
                    }
                    Ok(file)
                })
            };
            match opened {
                Ok(file) => {
                    self.active = Some(ActiveBeam {
                        peer: next.peer,
                        generation,
                        modified: next.modified,
                        deadline: None,
                        transfer_id: next.transfer_id,
                        name: next.name,
                        mime: next.mime,
                        total_bytes: next.total_bytes,
                        total_chunks: next.total_chunks,
                        next_chunk_index: 0,
                        sent_bytes: 0,
                        started_sent: false,
                        waiting_ack: false,
                        file,
                    });
                }
                Err(_) => {
                    return Some(BeamWireStep::Failed {
                        cancel_msg: None,
                        progress: FileBeamProgress {
                            transfer_id: next.transfer_id,
                            name: next.name,
                            sent_bytes: 0,
                            total_bytes: next.total_bytes,
                            pct: 0,
                            state: "failed".into(),
                            phone_name: Some(phone_name.to_string()),
                            saved_path: None,
                            reason: Some("Source changed, unavailable or transfer revoked".into()),
                        },
                    });
                }
            }
        }

        let act = self.active.as_mut()?;
        let revoked = (act.peer.as_str(), act.generation) != (peer, generation);
        if revoked || act.deadline.is_some_and(|d| Instant::now() >= d) {
            let id = act.transfer_id.clone();
            let reason = if revoked {
                "Transfer revoked"
            } else {
                "Storage acknowledgement timed out. Outcome unknown"
            };
            let progress = self.handle_ack(&id, false, None, Some(reason.into()), phone_name)?;
            return Some(BeamWireStep::Failed {
                cancel_msg: None,
                progress,
            });
        }
        if act.waiting_ack {
            return None;
        }
        if !act.started_sent {
            act.started_sent = true;
            let msg = BridgeMessage::FileBeamStart {
                transfer_id: act.transfer_id.clone(),
                name: act.name.clone(),
                mime: act.mime.clone(),
                total_bytes: act.total_bytes,
                total_chunks: act.total_chunks,
            };
            let progress = FileBeamProgress {
                transfer_id: act.transfer_id.clone(),
                name: act.name.clone(),
                sent_bytes: 0,
                total_bytes: act.total_bytes,
                pct: 0,
                state: "sending".into(),
                phone_name: Some(phone_name.to_string()),
                saved_path: None,
                reason: None,
            };
            return Some(BeamWireStep::Start { msg, progress });
        }

        let remaining = act.total_bytes.saturating_sub(act.sent_bytes);
        let to_read = (remaining as usize).min(FILE_BEAM_CHUNK_BYTES);
        if to_read == 0 {
            act.waiting_ack = true;
            return None;
        }
        let mut buf = vec![0u8; to_read];
        let result = act.file.read_exact(&mut buf).and_then(|_| {
            if to_read as u64 == remaining {
                let meta = act.file.metadata()?;
                if act.file.read(&mut [0; 1])? != 0
                    || meta.len() != act.total_bytes
                    || meta.modified()? != act.modified
                {
                    return Err(std::io::Error::other("Source changed"));
                }
                act.deadline = Some(Instant::now() + Duration::from_secs(30));
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                let idx = act.next_chunk_index;
                act.next_chunk_index = act.next_chunk_index.saturating_add(1);
                act.sent_bytes = act.sent_bytes.saturating_add(to_read as u64);
                if act.sent_bytes >= act.total_bytes || act.next_chunk_index >= act.total_chunks {
                    act.waiting_ack = true;
                }
                let header = serde_json::json!({
                    "type": "file_beam_chunk",
                    "transfer_id": act.transfer_id,
                    "index": idx,
                    "total_chunks": act.total_chunks,
                });
                let progress = FileBeamProgress {
                    transfer_id: act.transfer_id.clone(),
                    name: act.name.clone(),
                    sent_bytes: act.sent_bytes,
                    total_bytes: act.total_bytes,
                    pct: FileBeamProgress::pct_of(act.sent_bytes, act.total_bytes),
                    state: "sending".into(),
                    phone_name: Some(phone_name.to_string()),
                    saved_path: None,
                    reason: None,
                };
                Some(BeamWireStep::Chunk {
                    header,
                    payload: buf,
                    progress,
                })
            }
            Err(_) => {
                let failed = self.active.take()?;
                let cancel_msg = Some(BridgeMessage::FileBeamCancel {
                    transfer_id: failed.transfer_id.clone(),
                    reason: Some("File read error on PC".into()),
                });
                Some(BeamWireStep::Failed {
                    cancel_msg,
                    progress: FileBeamProgress {
                        transfer_id: failed.transfer_id,
                        name: failed.name,
                        sent_bytes: failed.sent_bytes,
                        total_bytes: failed.total_bytes,
                        pct: FileBeamProgress::pct_of(failed.sent_bytes, failed.total_bytes),
                        state: "failed".into(),
                        phone_name: Some(phone_name.to_string()),
                        saved_path: None,
                        reason: Some("File changed or could not be read".into()),
                    },
                })
            }
        }
    }

    pub fn handle_ack(
        &mut self,
        transfer_id: &str,
        ok: bool,
        saved_path: Option<String>,
        reason: Option<String>,
        phone_name: &str,
    ) -> Option<FileBeamProgress> {
        let matches = self
            .active
            .as_ref()
            .is_some_and(|a| a.transfer_id == transfer_id && (!ok || a.waiting_ack));
        if !matches {
            return None;
        }
        let done = self.active.take()?;
        Some(FileBeamProgress {
            transfer_id: done.transfer_id,
            name: done.name,
            sent_bytes: if ok {
                done.total_bytes
            } else {
                done.sent_bytes
            },
            total_bytes: done.total_bytes,
            pct: if ok {
                100
            } else {
                FileBeamProgress::pct_of(done.sent_bytes, done.total_bytes)
            },
            state: if ok { "sent" } else { "failed" }.into(),
            phone_name: Some(phone_name.to_string()),
            saved_path,
            reason,
        })
    }

    pub fn cancel_transfer(
        &mut self,
        transfer_id: Option<&str>,
        reason: &str,
        phone_name: &str,
    ) -> Option<(String, FileBeamProgress)> {
        if let Some(target) = transfer_id {
            if self
                .active
                .as_ref()
                .is_some_and(|a| a.transfer_id == target)
            {
                let act = self.active.take()?;
                return Some((
                    act.transfer_id.clone(),
                    FileBeamProgress {
                        transfer_id: act.transfer_id,
                        name: act.name,
                        sent_bytes: act.sent_bytes,
                        total_bytes: act.total_bytes,
                        pct: FileBeamProgress::pct_of(act.sent_bytes, act.total_bytes),
                        state: "cancelled".into(),
                        phone_name: Some(phone_name.to_string()),
                        saved_path: None,
                        reason: Some(reason.to_string()),
                    },
                ));
            }
            if let Some(pos) = self.queue.iter().position(|q| q.transfer_id == target) {
                let q = self.queue.remove(pos)?;
                return Some((
                    q.transfer_id.clone(),
                    FileBeamProgress {
                        transfer_id: q.transfer_id,
                        name: q.name,
                        sent_bytes: 0,
                        total_bytes: q.total_bytes,
                        pct: 0,
                        state: "cancelled".into(),
                        phone_name: Some(phone_name.to_string()),
                        saved_path: None,
                        reason: Some(reason.to_string()),
                    },
                ));
            }
            None
        } else {
            let act = self.active.take()?;
            Some((
                act.transfer_id.clone(),
                FileBeamProgress {
                    transfer_id: act.transfer_id,
                    name: act.name,
                    sent_bytes: act.sent_bytes,
                    total_bytes: act.total_bytes,
                    pct: FileBeamProgress::pct_of(act.sent_bytes, act.total_bytes),
                    state: "cancelled".into(),
                    phone_name: Some(phone_name.to_string()),
                    saved_path: None,
                    reason: Some(reason.to_string()),
                },
            ))
        }
    }

    /// Fails and drains all active + queued transfers (e.g. on disconnect or unpair).
    pub fn fail_all(&mut self, reason: &str, phone_name: &str) -> Vec<FileBeamProgress> {
        let mut out = Vec::new();
        if let Some(act) = self.active.take() {
            out.push(FileBeamProgress {
                transfer_id: act.transfer_id,
                name: act.name,
                sent_bytes: act.sent_bytes,
                total_bytes: act.total_bytes,
                pct: FileBeamProgress::pct_of(act.sent_bytes, act.total_bytes),
                state: "failed".into(),
                phone_name: Some(phone_name.to_string()),
                saved_path: None,
                reason: Some(reason.to_string()),
            });
        }
        while let Some(q) = self.queue.pop_front() {
            out.push(FileBeamProgress {
                transfer_id: q.transfer_id,
                name: q.name,
                sent_bytes: 0,
                total_bytes: q.total_bytes,
                pct: 0,
                state: "failed".into(),
                phone_name: Some(phone_name.to_string()),
                saved_path: None,
                reason: Some(reason.to_string()),
            });
        }
        out
    }
}

const MAX_CONCURRENT_INCOMING_BEAMS: usize = 4;

/// Completed incoming Phone -> PC File Beam ready for Shelf staging & optional folder copy.
#[derive(Debug)]
pub struct CompletedIncomingBeam {
    pub transfer_id: String,
    pub raw_name: String,
    pub total_bytes: u64,
    pub temp: tempfile::NamedTempFile,
}

#[derive(Debug)]
struct IncomingBeam {
    raw_name: String,
    total_bytes: u64,
    total_chunks: u32,
    next_chunk_index: u32,
    received_bytes: u64,
    temp: tempfile::NamedTempFile,
}

/// Bounded streaming receiver for Phone -> PC chunked File Beams (`ACTION_SEND` / `ACTION_SEND_MULTIPLE`).
/// Streams each incoming <= 256 KiB chunk directly to a temp file inside `staging_dir` so large
/// transfers never bloat RAM and rapid multi-file batches never race or clobber filenames.
#[derive(Debug, Default)]
pub struct IncomingFileBeamStore {
    active: HashMap<String, IncomingBeam>,
}

impl IncomingFileBeamStore {
    pub fn start(
        &mut self,
        staging_dir: &Path,
        transfer_id: String,
        raw_name: String,
        total_bytes: u64,
        total_chunks: u32,
    ) -> Result<(), String> {
        let tid = transfer_id.trim();
        if tid.is_empty() || tid.len() > 128 {
            return Err("Invalid incoming transfer id.".into());
        }
        let expected_chunks = compute_beam_chunks(total_bytes)?;
        if total_chunks != expected_chunks {
            return Err("Incoming file chunk count mismatch.".into());
        }
        if self.active.len() >= MAX_CONCURRENT_INCOMING_BEAMS && !self.active.contains_key(tid) {
            return Err("Too many concurrent incoming phone transfers.".into());
        }
        fs::create_dir_all(staging_dir)
            .map_err(|e| format!("Could not prepare phone staging folder: {e}"))?;
        if fs::symlink_metadata(staging_dir).map_or(true, |m| crate::platform::storage::linked(&m))
        {
            return Err("Unsafe staging directory".into());
        }
        let temp = tempfile::NamedTempFile::new_in(staging_dir)
            .map_err(|e| format!("Could not allocate temp file for incoming beam: {e}"))?;
        self.active.insert(
            tid.to_string(),
            IncomingBeam {
                raw_name,
                total_bytes,
                total_chunks,
                next_chunk_index: 0,
                received_bytes: 0,
                temp,
            },
        );
        Ok(())
    }

    pub fn push_chunk(
        &mut self,
        transfer_id: &str,
        index: u32,
        payload: &[u8],
    ) -> Result<Option<CompletedIncomingBeam>, String> {
        let tid = transfer_id.trim();
        if payload.len() > FILE_BEAM_CHUNK_BYTES {
            self.active.remove(tid);
            return Err("Incoming file chunk exceeds 256 KiB limit.".into());
        }
        let Some(beam) = self.active.get_mut(tid) else {
            return Err("Unknown or cancelled incoming file transfer.".into());
        };
        if index != beam.next_chunk_index {
            self.active.remove(tid);
            return Err("Out-of-order incoming file chunk.".into());
        }
        let next_bytes = beam.received_bytes.saturating_add(payload.len() as u64);
        if next_bytes > beam.total_bytes {
            self.active.remove(tid);
            return Err("Incoming file exceeded announced size.".into());
        }
        if let Err(err) = beam.temp.write_all(payload) {
            self.active.remove(tid);
            return Err(format!("Failed writing incoming file chunk: {err}"));
        }
        beam.next_chunk_index = beam.next_chunk_index.saturating_add(1);
        beam.received_bytes = next_bytes;

        if beam.next_chunk_index >= beam.total_chunks {
            let done = self
                .active
                .remove(tid)
                .ok_or_else(|| "Incoming transfer vanished.".to_string())?;
            if done.received_bytes != done.total_bytes {
                return Err("Incoming file size did not match announced total.".into());
            }

            return Ok(Some(CompletedIncomingBeam {
                transfer_id: tid.to_string(),
                raw_name: done.raw_name,
                total_bytes: done.total_bytes,
                temp: done.temp,
            }));
        }
        Ok(None)
    }

    pub fn cancel(&mut self, transfer_id: &str) -> bool {
        self.active.remove(transfer_id.trim()).is_some()
    }

    pub fn clear_all(&mut self) {
        self.active.clear();
    }
}

/// Strictly validates a Handoff URL:
/// - ONLY `http://` or `https://`
/// - `<= 2048` characters
/// - Zero ASCII control characters or whitespace
/// - Non-empty host segment
pub fn validate_handoff_url(raw: &str) -> Result<String, &'static str> {
    if raw.is_empty() {
        return Err("invalid_url");
    }
    if raw.chars().count() > MAX_HANDOFF_URL_LEN {
        return Err("url_too_long");
    }
    if raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("invalid_url");
    }
    let lower = raw.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return Err("unsupported_scheme");
    };
    let host_part = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host_part.is_empty()
        || host_part.starts_with('.')
        || host_part.contains('@')
        || raw.contains('\\')
        || !tauri::Url::parse(raw).is_ok_and(|u| u.has_host())
    {
        return Err("invalid_url");
    }
    Ok(raw.to_string())
}

pub(crate) static CLEAN_LINKS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

pub(super) fn reply_text(raw: &str) -> Result<String, &'static str> {
    let text: String = raw.chars().filter(|c| !c.is_control()).collect();
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 1024 {
        return Err("Reply must contain 1–1024 characters");
    }
    Ok(text.into())
}
pub(super) fn phone_target(action: &str, raw: &str) -> Result<String, &'static str> {
    if !matches!(action, "dial" | "whatsapp") {
        return Err("Unsupported phone action");
    }
    let number: String = raw
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '(' | ')'))
        .collect();
    let digits = number.strip_prefix('+').unwrap_or(&number);
    if !(7..=15).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid phone number");
    }
    Ok(number)
}
pub(super) fn outbound_link(
    op_id: String,
    raw: &str,
) -> Result<super::protocol::BridgeMessage, &'static str> {
    Ok(super::protocol::BridgeMessage::HandoffOpen {
        op_id,
        url: handoff_link(raw)?,
        title: None,
        source_app: None,
        timestamp_sec: None,
    })
}
#[test]
fn outbound_validation() {
    assert_eq!(reply_text(" hi\n").unwrap(), "hi");
    for bad in ["", "  ", "\n\t", &"a".repeat(1025)] {
        assert!(reply_text(bad).is_err())
    }
    assert!(reply_text(&"界".repeat(1024)).is_ok());
    for a in ["dial", "whatsapp"] {
        assert_eq!(phone_target(a, "+92 300-1234567").unwrap(), "+923001234567")
    }
    for bad in [
        "tel:foo",
        "javascript:1234567",
        "12",
        "1234567890123456",
        "123+4567",
    ] {
        assert!(phone_target("dial", bad).is_err())
    }
    assert!(phone_target("sms", "1234567").is_err());
    assert!(
        matches!(outbound_link("x".into(),"https://example.org/a?utm_source=x&b=1").unwrap(),super::protocol::BridgeMessage::HandoffOpen{url,..} if url=="https://example.org/a?b=1")
    );
}

pub fn handoff_link(raw: &str) -> Result<String, &'static str> {
    let valid = validate_handoff_url(raw)?;
    if CLEAN_LINKS.load(std::sync::atomic::Ordering::Relaxed) {
        return crate::link_cleaner::clean(&valid).ok_or("invalid_url");
    }
    Ok(valid)
}

/// Extracts a clean display domain from a validated `http(s)://` URL.
pub fn extract_handoff_domain(url: &str) -> String {
    let after_scheme = url.find("://").map(|i| &url[i + 3..]).unwrap_or(url);
    let host = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveCallInfo {
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_hint: Option<String>,
    pub timestamp: u64,
    pub media_paused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallMediaCommand {
    None,
    Pause,
    Resume(usize),
}

/// Deterministic state machine for Incoming Call Auto-Pause:
/// - Pauses SMTC media on `"ringing"`/`"active"` ONLY if `autopause_enabled && !paused_by_call && media_is_playing`.
/// - Stores the concrete paused `session_id` receipt via `record_paused_session(Some(id))`.
/// - Resumes ONLY that exact still-paused `session_id` on `"ended"` if `!media_is_playing`.
/// - Never starts music if media was already paused before the call or no pause receipt was recorded.
#[derive(Debug, Default, Clone)]
pub struct CallAutopauseTracker {
    pub paused_by_call: bool,
    pub paused_session_id: Option<usize>,
    pub active_call: Option<ActiveCallInfo>,
}

impl CallAutopauseTracker {
    /// Records the concrete SMTC `session_id` paused for the active call (or clears it if
    /// pausing failed so call-end never resumes an unrelated player).
    pub fn record_paused_session(&mut self, session_id: Option<usize>) {
        self.paused_session_id = session_id;
        self.paused_by_call = session_id.is_some();
        if let Some(ref mut act) = self.active_call {
            act.media_paused = self.paused_by_call;
        }
    }

    pub fn on_call_state(
        &mut self,
        raw_state: &str,
        caller_name: Option<String>,
        number_hint: Option<String>,
        timestamp: u64,
        autopause_enabled: bool,
        media_is_playing: bool,
    ) -> Option<(CallMediaCommand, ActiveCallInfo)> {
        let state = match raw_state.trim().to_ascii_lowercase().as_str() {
            "ringing" => "ringing",
            "active" => "active",
            "ended" => "ended",
            _ => return None,
        };
        let clean_name = caller_name
            .map(|s| s.trim().chars().take(80).collect::<String>())
            .filter(|s| !s.is_empty());
        let clean_hint = number_hint
            .map(|s| s.trim().chars().take(40).collect::<String>())
            .filter(|s| !s.is_empty());

        match state {
            "ringing" | "active" => {
                let cmd = if autopause_enabled && !self.paused_by_call && media_is_playing {
                    self.paused_by_call = true;
                    CallMediaCommand::Pause
                } else {
                    CallMediaCommand::None
                };
                let info = ActiveCallInfo {
                    state: state.to_string(),
                    caller_name: clean_name.or_else(|| {
                        self.active_call
                            .as_ref()
                            .and_then(|c| c.caller_name.clone())
                    }),
                    number_hint: clean_hint.or_else(|| {
                        self.active_call
                            .as_ref()
                            .and_then(|c| c.number_hint.clone())
                    }),
                    timestamp,
                    media_paused: self.paused_by_call,
                };
                self.active_call = Some(info.clone());
                Some((cmd, info))
            }
            "ended" => {
                let prev = self.active_call.take();
                let receipt = self.paused_session_id.take();
                let cmd = if self.paused_by_call {
                    self.paused_by_call = false;
                    match receipt {
                        Some(sid) if !media_is_playing => CallMediaCommand::Resume(sid),
                        _ => CallMediaCommand::None,
                    }
                } else {
                    CallMediaCommand::None
                };
                let info = ActiveCallInfo {
                    state: "ended".into(),
                    caller_name: clean_name
                        .or_else(|| prev.as_ref().and_then(|c| c.caller_name.clone())),
                    number_hint: clean_hint
                        .or_else(|| prev.as_ref().and_then(|c| c.number_hint.clone())),
                    timestamp,
                    media_paused: false,
                };
                Some((cmd, info))
            }
            _ => None,
        }
    }

    pub fn on_disconnect(&mut self, timestamp: u64) -> Option<ActiveCallInfo> {
        let info = self.active_call.as_mut()?;
        info.state = "disconnected_during_call".into();
        info.timestamp = timestamp;
        Some(info.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn file_beam_chunk_math_and_size_caps() {
        assert!(compute_beam_chunks(0).is_err());
        assert_eq!(compute_beam_chunks(1).unwrap(), 1);
        assert_eq!(
            compute_beam_chunks(FILE_BEAM_CHUNK_BYTES as u64).unwrap(),
            1
        );
        assert_eq!(
            compute_beam_chunks(FILE_BEAM_CHUNK_BYTES as u64 + 1).unwrap(),
            2
        );
        assert_eq!(compute_beam_chunks(MAX_FILE_BEAM_BYTES).unwrap(), 400);
        assert!(compute_beam_chunks(MAX_FILE_BEAM_BYTES + 1).is_err());
    }

    #[test]
    fn file_beam_queue_streams_chunks_handles_ack_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty.bin");
        fs::write(&empty, b"").unwrap();
        assert!(validate_beam_file(&empty).is_err());
        assert!(validate_beam_file(dir.path()).is_err());

        let f1 = dir.path().join("photo.jpg");
        let mut file = File::create(&f1).unwrap();
        let data1 = vec![0xABu8; FILE_BEAM_CHUNK_BYTES + 1024];
        file.write_all(&data1).unwrap();

        let f2 = dir.path().join("notes.txt");
        fs::write(&f2, b"hello phone").unwrap();

        let mut q = FileBeamQueue::default();
        let queued = q.enqueue_paths(&[f1, f2], "peer", 1).unwrap();
        assert_eq!(queued.len(), 2);
        assert_eq!(queued[0].total_chunks, 2);
        assert_eq!(queued[1].total_chunks, 1);

        // Step 1: FileBeamStart for f1
        let s1 = q.next_step("Pixel 6a", "peer", 1).unwrap();
        assert!(matches!(s1, BeamWireStep::Start { .. }));
        // Step 2: Chunk 0 (256 KiB)
        let s2 = q.next_step("Pixel 6a", "peer", 1).unwrap();
        match s2 {
            BeamWireStep::Chunk {
                header,
                payload,
                progress,
            } => {
                assert_eq!(header["type"], "file_beam_chunk");
                assert_eq!(header["index"], 0);
                assert_eq!(header["total_chunks"], 2);
                assert_eq!(payload.len(), FILE_BEAM_CHUNK_BYTES);
                assert_eq!(progress.state, "sending");
            }
            _ => panic!("expected chunk 0"),
        }
        // Step 3: Chunk 1 (1024 B)
        let s3 = q.next_step("Pixel 6a", "peer", 1).unwrap();
        match s3 {
            BeamWireStep::Chunk {
                header,
                payload,
                progress,
            } => {
                assert_eq!(header["index"], 1);
                assert_eq!(payload.len(), 1024);
                assert_eq!(progress.pct, 100);
            }
            _ => panic!("expected chunk 1"),
        }
        // Now waiting for ack from phone before starting f2
        assert!(!q.has_ready_work());
        assert!(q.next_step("Pixel 6a", "peer", 1).is_none());

        let tid1 = q.active_transfer_id().unwrap().to_string();
        let ack = q
            .handle_ack(
                &tid1,
                true,
                Some("Downloads/StartUp/photo.jpg".into()),
                None,
                "Pixel 6a",
            )
            .unwrap();
        assert_eq!(ack.state, "sent");
        assert_eq!(ack.pct, 100);

        // Now f2 is ready; start and cancel it
        assert!(q.has_ready_work());
        let s4 = q.next_step("Pixel 6a", "peer", 1).unwrap();
        assert!(matches!(s4, BeamWireStep::Start { .. }));
        let tid2 = q.active_transfer_id().unwrap().to_string();
        let (cancelled_id, cancel_prog) = q
            .cancel_transfer(Some(&tid2), "Cancelled by user", "Pixel 6a")
            .unwrap();
        assert_eq!(cancelled_id, tid2);
        assert_eq!(cancel_prog.state, "cancelled");
        assert!(!q.has_ready_work());
    }

    #[test]
    fn revoked_changed_and_unacknowledged_beams() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let mut q = FileBeamQueue::default();
        for (peer, generation) in [("other", 1), ("p", 2), ("p", 1)] {
            fs::write(&path, b"abc").unwrap();
            q.enqueue_paths(std::slice::from_ref(&path), "p", 1)
                .unwrap();
            if peer == "p" && generation == 1 {
                fs::write(&path, b"abcd").unwrap();
            }
            assert!(matches!(
                q.next_step("phone", peer, generation),
                Some(BeamWireStep::Failed { .. })
            ));
        }
        for grow in [true, false] {
            q.enqueue_paths(std::slice::from_ref(&path), "p", 1)
                .unwrap();
            q.next_step("phone", "p", 1).unwrap();
            if grow {
                fs::write(&path, b"abcde").unwrap();
            } else {
                q.next_step("phone", "p", 1).unwrap();
                q.active.as_mut().unwrap().deadline = Some(Instant::now());
            }
            assert!(matches!(
                q.next_step("phone", "p", 1),
                Some(BeamWireStep::Failed { .. })
            ));
        }
    }
    #[test]
    fn handoff_url_sanitization_blocks_dangerous_schemes() {
        assert!(validate_handoff_url("https://youtu.be/dQw4w9WgXcQ?t=252").is_ok());
        assert!(validate_handoff_url("http://example.com/docs").is_ok());
        assert_eq!(
            extract_handoff_domain("https://www.youtube.com/watch?v=abc"),
            "youtube.com"
        );

        for bad in [
            "file:///C:/Windows/System32/cmd.exe",
            "javascript:alert(1)",
            "ms-msdt:/id PCWDiagnostic",
            "cmd:/c calc",
            "shell:MyComputerFolder",
            "data:text/html,<script>alert(1)</script>",
            "https://example.com/foo bar",
            "https://example.com/\r\nEvil",
            "https://",
            "",
        ] {
            assert!(
                validate_handoff_url(bad).is_err(),
                "expected rejection for {bad}"
            );
        }

        let too_long = format!("https://example.com/{}", "a".repeat(MAX_HANDOFF_URL_LEN));
        assert_eq!(validate_handoff_url(&too_long), Err("url_too_long"));
    }

    #[test]
    fn incoming_call_autopause_state_machine() {
        let mut tracker = CallAutopauseTracker::default();

        // 1. Media playing + autopause enabled -> pauses on ringing & records session receipt
        let (cmd, info) = tracker
            .on_call_state(
                "ringing",
                Some("Alex".into()),
                Some("+1 555-0199".into()),
                100,
                true,
                true,
            )
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::Pause);
        tracker.record_paused_session(Some(42));
        assert!(tracker.paused_by_call);
        assert_eq!(tracker.paused_session_id, Some(42));
        assert!(info.media_paused);

        // 2. Call becomes active -> does NOT pause again
        let (cmd, info) = tracker
            .on_call_state("active", None, None, 105, true, false)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::None);
        assert!(tracker.paused_by_call);
        assert_eq!(info.caller_name.as_deref(), Some("Alex"));

        // 3. Call ends while media still paused -> resumes ONLY session 42 & resets receipt
        let (cmd, info) = tracker
            .on_call_state("ended", None, None, 160, true, false)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::Resume(42));
        assert!(!tracker.paused_by_call);
        assert_eq!(tracker.paused_session_id, None);
        assert!(!info.media_paused);

        // 4. Media already paused before call -> never pauses, never starts music on ended!
        let (cmd, info) = tracker
            .on_call_state("ringing", Some("Sam".into()), None, 200, true, false)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::None);
        assert!(!tracker.paused_by_call);
        assert!(!info.media_paused);

        let (cmd, _) = tracker
            .on_call_state("ended", None, None, 210, true, false)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::None);

        // 5. Disconnect during call with recorded receipt -> resumes exact session cleanly
        let (cmd, _) = tracker
            .on_call_state("ringing", Some("Taylor".into()), None, 300, true, true)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::Pause);
        tracker.record_paused_session(Some(77));
        let lost = tracker.on_disconnect(320).unwrap();
        assert_eq!(lost.state, "disconnected_during_call");
        assert_eq!(tracker.paused_session_id, Some(77));
        let (cmd, info) = tracker
            .on_call_state("ended", None, None, 321, true, false)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::Resume(77));
        assert_eq!(info.state, "ended");
        assert!(!tracker.paused_by_call);

        // 6. Pause failed (no receipt recorded) -> call end must NOT resume any player
        let (cmd, _) = tracker
            .on_call_state("ringing", Some("Jordan".into()), None, 400, true, true)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::Pause);
        tracker.record_paused_session(None);
        let (cmd, _) = tracker
            .on_call_state("ended", None, None, 410, true, false)
            .unwrap();
        assert_eq!(cmd, CallMediaCommand::None);
    }

    #[test]
    fn ring_phone_window_restriction_rejects_dock() {
        assert!(is_privileged_phone_window("notch"));
        assert!(is_privileged_phone_window("settings"));
        assert!(!is_privileged_phone_window("dock"));
        assert!(!is_privileged_phone_window("other"));
    }

    #[test]
    fn incoming_file_beam_streams_multifile_batch_and_cleans_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = IncomingFileBeamStore::default();

        // Two files in rapid sequence (simulating ACTION_SEND_MULTIPLE)
        let part_a = vec![0x11u8; FILE_BEAM_CHUNK_BYTES];
        let part_b = vec![0x22u8; 512];
        let total1 = (part_a.len() + part_b.len()) as u64;
        store
            .start(dir.path(), "rx-1".into(), "deck.pdf".into(), total1, 2)
            .unwrap();
        store
            .start(dir.path(), "rx-2".into(), "clip.mp4".into(), 5, 1)
            .unwrap();

        assert!(store.push_chunk("rx-1", 0, &part_a).unwrap().is_none());
        let done2 = store.push_chunk("rx-2", 0, b"hello").unwrap().unwrap();
        assert_eq!(done2.raw_name, "clip.mp4");
        assert_eq!(fs::read(done2.temp.path()).unwrap(), b"hello");

        let done1 = store.push_chunk("rx-1", 1, &part_b).unwrap().unwrap();
        assert_eq!(done1.raw_name, "deck.pdf");
        assert_eq!(done1.total_bytes, total1);
        assert_eq!(fs::read(done1.temp.path()).unwrap().len(), total1 as usize);

        // Cancelled transfer cleans up cleanly
        store
            .start(dir.path(), "rx-3".into(), "abort.zip".into(), 10, 1)
            .unwrap();
        assert!(store.cancel("rx-3"));
        assert!(store.push_chunk("rx-3", 0, b"1234567890").is_err());
    }
}
