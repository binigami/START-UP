//! Persistent local PC identity, 256-bit shared pairing token, and offline QR payload.
//! Pairing tokens are sealed with Windows current-user DPAPI at rest in
//! `app_config_dir/phone_bridge.json` and never logged.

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

pub(crate) fn fill_os_random(buf: &mut [u8]) -> Result<(), String> {
    #[cfg(windows)]
    {
        crate::platform::windows::crypto::fill_random(buf)
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        let mut f =
            fs::File::open("/dev/urandom").map_err(|e| format!("CSPRNG open failed: {e}"))?;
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

    /// Count failed transcript proofs against the live challenge.
    pub fn verify_attempt(
        &mut self,
        verify: &dyn Fn(&str) -> bool,
        now_secs: u64,
    ) -> OtpAttemptOutcome {
        if self.is_expired(now_secs) {
            return OtpAttemptOutcome::Expired;
        }
        if self.failed_attempts >= MAX_OTP_ATTEMPTS {
            return OtpAttemptOutcome::LockedOut;
        }
        if verify(&self.code) {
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
    #[serde(default)]
    pub peer_device_id: String,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingConfig {
    pub device_id: String,
    /// 256-bit base64url shared secret token. Never print or log this field.
    pub token: String,
    pub port: u16,
    pub adb_port: u16,
    pub paired: Option<PairedDevice>,
}

/// On-disk representation of `phone_bridge.json`.
/// On Windows, `token_dpapi` stores the current-user DPAPI-sealed token and `token` is omitted.
/// Legacy plaintext `token` entries are transparently migrated to `token_dpapi` on load.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PairingConfigDisk {
    device_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token_dpapi: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    token: Option<String>,
    port: u16,
    adb_port: u16,
    #[serde(default)]
    paired: Option<PairedDevice>,
}

impl PairingConfig {
    fn to_disk(&self) -> Result<PairingConfigDisk, String> {
        #[cfg(windows)]
        {
            let sealed = crate::platform::windows::crypto::dpapi_protect_current_user(
                self.token.as_bytes(),
            )?;
            Ok(PairingConfigDisk {
                device_id: self.device_id.clone(),
                token_dpapi: Some(URL_SAFE_NO_PAD.encode(sealed)),
                token: None,
                port: self.port,
                adb_port: self.adb_port,
                paired: self.paired.clone(),
            })
        }
        #[cfg(not(windows))]
        {
            Ok(PairingConfigDisk {
                device_id: self.device_id.clone(),
                token_dpapi: None,
                token: Some(self.token.clone()),
                port: self.port,
                adb_port: self.adb_port,
                paired: self.paired.clone(),
            })
        }
    }

    fn from_disk(disk: PairingConfigDisk) -> Option<(Self, bool)> {
        let mut migrated = false;
        let token = if let Some(dpapi_b64) = disk.token_dpapi.as_deref() {
            #[cfg(windows)]
            {
                let blob = URL_SAFE_NO_PAD.decode(dpapi_b64.trim()).ok()?;
                let (raw, legacy) =
                    crate::platform::windows::crypto::open_bridge_token(&blob).ok()?;
                if legacy {
                    migrated = true;
                }
                String::from_utf8(raw).ok()?
            }
            #[cfg(not(windows))]
            {
                let _ = dpapi_b64;
                disk.token.clone()?
            }
        } else {
            let legacy_plain = disk.token.clone()?;
            #[cfg(windows)]
            {
                migrated = true;
            }
            legacy_plain
        };

        if token.len() < 32 || disk.device_id.is_empty() {
            return None;
        }
        let port = if disk.port == 0 {
            DEFAULT_TCP_PORT
        } else {
            disk.port
        };
        let adb_port = if disk.adb_port == 0 {
            DEFAULT_ADB_PORT
        } else {
            disk.adb_port
        };
        Some((
            Self {
                device_id: disk.device_id,
                token,
                port,
                adb_port,
                paired: disk.paired,
            },
            migrated,
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrPayload {
    pub pc_device_id: String,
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
            if let Ok(disk) = serde_json::from_slice::<PairingConfigDisk>(&bytes) {
                if let Some((cfg, migrated)) = Self::from_disk(disk) {
                    if migrated {
                        if let Err(err) = cfg.save_to(&path) {
                            eprintln!("Could not migrate pairing storage: {err}");
                        }
                    }
                    return (cfg, path);
                }
            }
        }
        let fresh = Self::fresh();
        if path.exists() {
            let mut backup = path.with_extension("json.corrupt");
            if backup.exists() {
                backup = path.with_extension(format!("json.{}.corrupt", fresh.device_id));
            }
            if let Err(err) = fs::rename(&path, &backup) {
                eprintln!("Cannot preserve corrupt pairing file: {err}");
                return (fresh, config_dir.join("phone_bridge.recovered.json"));
            }
            eprintln!("Unreadable pairing file preserved as .corrupt");
        }
        if let Err(err) = fresh.save_to(&path) {
            eprintln!("Cannot persist pairing identity: {err}");
        }
        (fresh, path)
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let disk = self.to_disk()?;
        crate::shelf::save(path, &disk)
    }

    pub fn qr_payload(
        &self,
        pc_name: String,
        ips: Vec<String>,
        bt_mac: Option<String>,
    ) -> QrPayload {
        QrPayload {
            pc_device_id: self.device_id.clone(),
            v: super::protocol::PROTOCOL_VERSION,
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

#[test]
fn qr_identity_and_disk_recovery() {
    let d = tempfile::tempdir().unwrap();
    let (c, p) = PairingConfig::load_or_create(d.path());
    let j = serde_json::to_value(c.qr_payload("pc".into(), vec![], None)).unwrap();
    assert!(!c.device_id.is_empty());
    assert_eq!(j["pc_device_id"], c.device_id);
    c.save_to(&p).unwrap();
    #[cfg(windows)]
    {
        let mut disk = c.to_disk().unwrap();
        assert!(disk.token_dpapi.take().is_some());
        disk.token = Some(c.token.clone());
        crate::shelf::save(&p, &disk).unwrap();
        assert_eq!(PairingConfig::load_or_create(d.path()).0, c);
        let sealed: PairingConfigDisk =
            serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert!(sealed.token.is_none() && sealed.token_dpapi.is_some());
    }
    assert_eq!(PairingConfig::load_or_create(d.path()).0, c);
    std::fs::write(&p, b"bad").unwrap();
    assert_ne!(
        PairingConfig::load_or_create(d.path()).0.device_id,
        c.device_id
    );
    assert!(std::fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .any(|e| std::fs::read(e.path()).unwrap() == b"bad"));
}
