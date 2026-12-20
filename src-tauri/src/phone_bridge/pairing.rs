//! Persistent local PC identity, 256-bit shared pairing token, and offline QR payload.
//! Pairing tokens are stored only in `app_config_dir/phone_bridge.json` and never logged.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const DEFAULT_TCP_PORT: u16 = 47821;
pub const DEFAULT_ADB_PORT: u16 = 47822;
pub const STARTUP_SPP_UUID: &str = "8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    pub phone_name: String,
    #[serde(default)]
    pub phone_bt_mac: Option<String>,
    #[serde(default)]
    pub last_ip: Option<String>,
    #[serde(default)]
    pub paired_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingConfig {
    pub device_id: String,
    /// 256-bit base64url shared secret token. Never print or log this field.
    pub token: String,
    pub port: u16,
    pub adb_port: u16,
    #[serde(default)]
    pub paired: Option<PairedDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrPayload {
    pub v: u8,
    pub pc_name: String,
    pub ips: Vec<String>,
    pub port: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bt_mac: Option<String>,
    pub bt_uuid: String,
    pub token: String,
    pub adb_port: u16,
}

fn generate_256bit_secret(salt: &str) -> String {
    let mut hasher = Sha256::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(now.to_le_bytes());
    hasher.update(std::process::id().to_le_bytes());
    hasher.update(salt.as_bytes());
    // Mix stack/heap address entropy + monotonic instant
    let probe = Box::new(0u64);
    let ptr_addr = (&*probe as *const u64) as usize;
    hasher.update(ptr_addr.to_le_bytes());
    let mut hasher2 = Sha256::new();
    hasher2.update(hasher.finalize());
    hasher2.update(std::time::Instant::now().elapsed().as_nanos().to_le_bytes());
    let digest = hasher2.finalize();
    URL_SAFE_NO_PAD.encode(digest)
}

impl PairingConfig {
    pub fn fresh() -> Self {
        let id_full = generate_256bit_secret("startup-device-id");
        let device_id = id_full.chars().take(16).collect();
        let token = generate_256bit_secret("startup-pairing-token-256");
        Self {
            device_id,
            token,
            port: DEFAULT_TCP_PORT,
            adb_port: DEFAULT_ADB_PORT,
            paired: None,
        }
    }

    pub fn rotate_token(&mut self) {
        self.token = generate_256bit_secret("startup-rotate-token-256");
    }

    pub fn load_or_create(config_dir: &Path) -> (Self, PathBuf) {
        let path = config_dir.join("phone_bridge.json");
        if let Ok(bytes) = fs::read(&path) {
            if let Ok(mut cfg) = serde_json::from_slice::<Self>(&bytes) {
                if cfg.port == 0 {
                    cfg.port = DEFAULT_TCP_PORT;
                }
                if cfg.adb_port == 0 {
                    cfg.adb_port = DEFAULT_ADB_PORT;
                }
                if cfg.token.len() >= 32 && !cfg.device_id.is_empty() {
                    return (cfg, path);
                }
            }
        }
        let fresh = Self::fresh();
        let _ = crate::shelf::save(&path, &fresh);
        (fresh, path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        crate::shelf::save(path, self)
    }

    pub fn qr_payload(&self, pc_name: String, ips: Vec<String>, bt_mac: Option<String>) -> QrPayload {
        QrPayload {
            v: 1,
            pc_name,
            ips,
            port: self.port,
            bt_mac,
            bt_uuid: STARTUP_SPP_UUID.to_string(),
            token: self.token.clone(),
            adb_port: self.adb_port,
        }
    }

    /// Returns a compact manual pairing code (base64url JSON) for fallback entry.
    pub fn manual_code(&self, payload: &QrPayload) -> String {
        let compact = serde_json::to_vec(payload).unwrap_or_default();
        URL_SAFE_NO_PAD.encode(compact)
    }
}

pub fn build_qr_svg(payload: &QrPayload) -> Result<String, String> {
    let json = serde_json::to_string(payload).map_err(|e| format!("QR JSON error: {e}"))?;
    super::qr::render_svg(&json)
}
