//! Persistent local PC identity, 256-bit shared pairing token, and offline QR payload.
//! Pairing tokens are stored only in `app_config_dir/phone_bridge.json` and never logged.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const DEFAULT_TCP_PORT: u16 = 47821;
pub const DEFAULT_ADB_PORT: u16 = 47822;
pub const STARTUP_SPP_UUID: &str = "8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f";
pub const OTP_TTL_SECS: u64 = 120;
pub const MAX_OTP_ATTEMPTS: u8 = 5;
pub const OTP_LOCKOUT_COOLDOWN_SECS: u64 = 15;

fn fill_os_random(buf: &mut [u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        crate::platform::windows::crypto::fill_random(buf)
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        let mut f = fs::File::open("/dev/urandom").map_err(|e| format!("CSPRNG open failed: {e}"))?;
        f.read_exact(buf)
            .map_err(|e| format!("CSPRNG read failed: {e}"))
    }
}

/// Generates an unbiased random integer in `0..1_000_000` using OS CSPRNG rejection sampling.
fn generate_unbiased_otp_number() -> u32 {
    const LIMIT: u32 = (u32::MAX / 1_000_000) * 1_000_000;
    let mut bytes = [0u8; 4];
    loop {
        if fill_os_random(&mut bytes).is_err() {
            // Emergency fallback should never occur on Windows Vista+.
            panic!("OS CSPRNG unavailable for OTP generation");
        }
        let val = u32::from_be_bytes(bytes);
        if val < LIMIT {
            return val % 1_000_000;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtpAttemptOutcome {
    Accepted,
    Expired,
    Invalid { remaining: u8 },
    LockedOut,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtpChallenge {
    /// Raw 6-digit numeric OTP (e.g. `"482916"`).
    pub code: String,
    /// Display-friendly spaced form (e.g. `"482 916"`).
    pub formatted: String,
    /// Unix timestamp (seconds) when this OTP expires.
    pub expires_at: u64,
    /// Number of failed verification attempts against this challenge.
    #[serde(skip)]
    pub failed_attempts: u8,
}

impl OtpChallenge {
    /// Generates a fresh 6-digit numeric OTP valid for `OTP_TTL_SECS` (120 seconds)
    /// using OS CSPRNG rejection sampling.
    pub fn generate(now_secs: u64) -> Self {
        let num = generate_unbiased_otp_number();
        let code = format!("{num:06}");
        let formatted = format!("{} {}", &code[0..3], &code[3..6]);
        Self {
            code,
            formatted,
            expires_at: now_secs.saturating_add(OTP_TTL_SECS),
            failed_attempts: 0,
        }
    }

    pub fn is_expired(&self, now_secs: u64) -> bool {
        now_secs > self.expires_at
    }

    /// Constant-time validation against a user/phone-supplied 6-digit OTP (ignores spaces/hyphens).
    pub fn verify(&self, candidate: &str, now_secs: u64) -> bool {
        if self.is_expired(now_secs) || self.failed_attempts >= MAX_OTP_ATTEMPTS {
            return false;
        }
        let cleaned: String = candidate
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        if cleaned.len() != 6 {
            return false;
        }
        super::protocol::constant_time_eq(self.code.as_bytes(), cleaned.as_bytes())
    }

    /// Stateful verification enforcing a strict max of `MAX_OTP_ATTEMPTS` (5) failed tries.
    pub fn verify_attempt(&mut self, candidate: &str, now_secs: u64) -> OtpAttemptOutcome {
        if self.is_expired(now_secs) {
            return OtpAttemptOutcome::Expired;
        }
        if self.failed_attempts >= MAX_OTP_ATTEMPTS {
            return OtpAttemptOutcome::LockedOut;
        }
        if self.verify(candidate, now_secs) {
            return OtpAttemptOutcome::Accepted;
        }
        self.failed_attempts = self.failed_attempts.saturating_add(1);
        if self.failed_attempts >= MAX_OTP_ATTEMPTS {
            OtpAttemptOutcome::LockedOut
        } else {
            OtpAttemptOutcome::Invalid {
                remaining: MAX_OTP_ATTEMPTS.saturating_sub(self.failed_attempts),
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedDevice {
    pub phone_name: String,
    #[serde(default)]
    pub phone_bt_mac: Option<String>,
    #[serde(default)]
    pub last_ip: Option<String>,
    #[serde(default)]
    pub usb_serial: Option<String>,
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

fn generate_256bit_secret() -> String {
    let mut raw = [0u8; 32];
    if fill_os_random(&mut raw).is_err() {
        panic!("OS CSPRNG unavailable for 256-bit secret generation");
    }
    URL_SAFE_NO_PAD.encode(raw)
}

impl PairingConfig {
    pub fn fresh() -> Self {
        let id_full = generate_256bit_secret();
        let device_id = id_full.chars().take(16).collect();
        let token = generate_256bit_secret();
        Self {
            device_id,
            token,
            port: DEFAULT_TCP_PORT,
            adb_port: DEFAULT_ADB_PORT,
            paired: None,
        }
    }

    pub fn rotate_token(&mut self) {
        self.token = generate_256bit_secret();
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
