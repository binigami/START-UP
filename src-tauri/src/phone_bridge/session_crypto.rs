//! Phone Bridge v2 session cryptography:
//! - Mutual HKDF-SHA256 + HMAC-SHA256 challenge-response handshake (zero plaintext token on wire)
//! - Encrypted 6-digit OTP token handoff (`startup-otp-v2`)
//! - Per-frame AES-256-GCM authenticated encryption with monotonic 64-bit counters and AAD
//! - Incremental `EncryptedFrameReader` that preserves partial frames across socket timeouts.

use super::{
    pairing::fill_os_random,
    protocol::{
        constant_time_eq, decode_frame_body, encode_binary_body, encode_json_body,
        read_cleartext_frame, write_cleartext_json_frame, BridgeMessage, FramePoll, OtpGrant,
        WireFrame, MAX_BINARY_FRAME_BYTES, PROTOCOL_VERSION,
    },
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::io::{self, Read, Write};

pub const BRIDGE_V2_INFO: &[u8] = b"startup-bridge-v2";
pub const OTP_V2_INFO: &[u8] = b"startup-otp-v2";
pub const OTP_GRANT_AAD: &[u8] = b"startup-otp-grant-v2";

pub const NONCE_BYTES: usize = 32;
pub const GCM_NONCE_LEN: usize = 12;
pub const GCM_TAG_LEN: usize = 16;

/// Direction byte encoded as byte 0 of the 12-byte AES-GCM nonce and byte 4 of AAD.
pub const DIR_C2S: u8 = 0x01; // Phone -> PC
pub const DIR_S2C: u8 = 0x02; // PC -> Phone
pub const DIR_OTP_GRANT: u8 = 0x03; // PC -> Phone one-time encrypted token grant

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerRole {
    /// Windows PC (server role: transmits with `s2c_key` / `DIR_S2C`, receives with `c2s_key` / `DIR_C2S`).
    Pc,
    /// Android Companion (client role: transmits with `c2s_key` / `DIR_C2S`, receives with `s2c_key` / `DIR_S2C`).
    #[cfg_attr(not(test), allow(dead_code))]
    Phone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionKeys {
    pub auth_key: [u8; 32],
    pub c2s_key: [u8; 32],
    pub s2c_key: [u8; 32],
}

fn crypto_hmac_sha256(key: &[u8], data: &[u8]) -> Result<[u8; 32], String> {
    #[cfg(windows)]
    {
        crate::platform::windows::crypto::hmac_sha256(key, data)
    }
    #[cfg(not(windows))]
    {
        let _ = (key, data);
        Err("CNG HMAC-SHA256 requires Windows".into())
    }
}

fn crypto_hkdf_sha256(salt: &[u8], ikm: &[u8], info: &[u8], out_len: usize) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        crate::platform::windows::crypto::hkdf_sha256(salt, ikm, info, out_len)
    }
    #[cfg(not(windows))]
    {
        let _ = (salt, ikm, info, out_len);
        Err("CNG HKDF-SHA256 requires Windows".into())
    }
}

fn crypto_aes_gcm_encrypt(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<(Vec<u8>, [u8; 16]), String> {
    #[cfg(windows)]
    {
        crate::platform::windows::crypto::aes_256_gcm_encrypt(key, nonce, aad, plaintext)
    }
    #[cfg(not(windows))]
    {
        let _ = (key, nonce, aad, plaintext);
        Err("CNG AES-256-GCM requires Windows".into())
    }
}

fn crypto_aes_gcm_decrypt(
    key: &[u8; 32],
    nonce: &[u8; 12],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8; 16],
) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        crate::platform::windows::crypto::aes_256_gcm_decrypt(key, nonce, aad, ciphertext, tag)
    }
    #[cfg(not(windows))]
    {
        let _ = (key, nonce, aad, ciphertext, tag);
        Err("CNG AES-256-GCM requires Windows".into())
    }
}

/// Derives `(auth_key, c2s_key, s2c_key)` via
/// `HKDF-SHA256(ikm = shared_token, salt = phone_nonce || pc_nonce, info = "startup-bridge-v2")`.
pub fn derive_session_keys(
    shared_token: &str,
    phone_nonce: &[u8; NONCE_BYTES],
    pc_nonce: &[u8; NONCE_BYTES],
) -> Result<SessionKeys, String> {
    let mut salt = [0u8; NONCE_BYTES * 2];
    salt[..NONCE_BYTES].copy_from_slice(phone_nonce);
    salt[NONCE_BYTES..].copy_from_slice(pc_nonce);
    let okm = crypto_hkdf_sha256(&salt, shared_token.as_bytes(), BRIDGE_V2_INFO, 96)?;
    let mut auth_key = [0u8; 32];
    let mut c2s_key = [0u8; 32];
    let mut s2c_key = [0u8; 32];
    auth_key.copy_from_slice(&okm[0..32]);
    c2s_key.copy_from_slice(&okm[32..64]);
    s2c_key.copy_from_slice(&okm[64..96]);
    Ok(SessionKeys {
        auth_key,
        c2s_key,
        s2c_key,
    })
}

/// Computes `HMAC-SHA256(auth_key, role_label || phone_nonce || pc_nonce || device_id)`.
pub fn compute_auth_proof(
    auth_key: &[u8; 32],
    role: PeerRole,
    phone_nonce: &[u8; NONCE_BYTES],
    pc_nonce: &[u8; NONCE_BYTES],
    device_id: &str,
) -> Result<[u8; 32], String> {
    let role_label: &[u8] = match role {
        PeerRole::Phone => b"phone",
        PeerRole::Pc => b"pc",
    };
    let mut msg = Vec::with_capacity(role_label.len() + NONCE_BYTES * 2 + device_id.len());
    msg.extend_from_slice(role_label);
    msg.extend_from_slice(phone_nonce);
    msg.extend_from_slice(pc_nonce);
    msg.extend_from_slice(device_id.as_bytes());
    crypto_hmac_sha256(auth_key, &msg)
}

/// Builds the 12-byte AES-256-GCM nonce: `direction_byte || 0x000000 || u64_be_counter`.
pub fn build_frame_nonce(direction_byte: u8, counter: u64) -> [u8; GCM_NONCE_LEN] {
    let mut nonce = [0u8; GCM_NONCE_LEN];
    nonce[0] = direction_byte;
    nonce[4..12].copy_from_slice(&counter.to_be_bytes());
    nonce
}

/// Builds the 5-byte frame AAD: `enc_len_be (4B) || direction_byte (1B)`.
pub fn build_frame_aad(enc_len: u32, direction_byte: u8) -> [u8; 5] {
    let mut aad = [0u8; 5];
    aad[0..4].copy_from_slice(&enc_len.to_be_bytes());
    aad[4] = direction_byte;
    aad
}

/// Derives the one-time AES-256-GCM key for OTP token handoff:
/// `HKDF-SHA256(ikm = clean_otp_digits, salt = phone_nonce || pc_nonce, info = "startup-otp-v2")`.
pub fn derive_otp_handoff_key(
    clean_otp_digits: &str,
    phone_nonce: &[u8; NONCE_BYTES],
    pc_nonce: &[u8; NONCE_BYTES],
) -> Result<[u8; 32], String> {
    let mut salt = [0u8; NONCE_BYTES * 2];
    salt[..NONCE_BYTES].copy_from_slice(phone_nonce);
    salt[NONCE_BYTES..].copy_from_slice(pc_nonce);
    let okm = crypto_hkdf_sha256(&salt, clean_otp_digits.as_bytes(), OTP_V2_INFO, 32)?;
    let mut key = [0u8; 32];
    key.copy_from_slice(&okm);
    Ok(key)
}

/// Encrypts the newly issued pairing token for `pair_otp_response` using the one-time OTP key.
/// Returns `base64url_nopad(ciphertext || tag_16)`.
pub fn seal_otp_token(
    clean_otp_digits: &str,
    phone_nonce: &[u8; NONCE_BYTES],
    pc_nonce: &[u8; NONCE_BYTES],
    token: &str,
) -> Result<String, String> {
    let key = derive_otp_handoff_key(clean_otp_digits, phone_nonce, pc_nonce)?;
    let nonce = build_frame_nonce(DIR_OTP_GRANT, 0);
    let (ct, tag) = crypto_aes_gcm_encrypt(&key, &nonce, OTP_GRANT_AAD, token.as_bytes())?;
    let mut combined = Vec::with_capacity(ct.len() + GCM_TAG_LEN);
    combined.extend_from_slice(&ct);
    combined.extend_from_slice(&tag);
    Ok(URL_SAFE_NO_PAD.encode(combined))
}

/// Decrypts `encrypted_token_b64` from `pair_otp_response` using the one-time OTP key.
#[cfg_attr(not(test), allow(dead_code))]
pub fn unseal_otp_token(
    clean_otp_digits: &str,
    phone_nonce: &[u8; NONCE_BYTES],
    pc_nonce: &[u8; NONCE_BYTES],
    encrypted_token_b64: &str,
) -> Result<String, String> {
    let key = derive_otp_handoff_key(clean_otp_digits, phone_nonce, pc_nonce)?;
    let raw = URL_SAFE_NO_PAD
        .decode(encrypted_token_b64.trim())
        .map_err(|_| "Invalid base64url encrypted OTP token".to_string())?;
    if raw.len() <= GCM_TAG_LEN {
        return Err("Encrypted OTP token truncated".into());
    }
    let split = raw.len() - GCM_TAG_LEN;
    let mut tag = [0u8; GCM_TAG_LEN];
    tag.copy_from_slice(&raw[split..]);
    let nonce = build_frame_nonce(DIR_OTP_GRANT, 0);
    let pt = crypto_aes_gcm_decrypt(&key, &nonce, OTP_GRANT_AAD, &raw[..split], &tag)?;
    String::from_utf8(pt).map_err(|_| "Decrypted token is not valid UTF-8".to_string())
}

fn decode_nonce_32(b64: &str) -> Result<[u8; NONCE_BYTES], String> {
    let raw = URL_SAFE_NO_PAD
        .decode(b64.trim())
        .map_err(|_| "Invalid base64url nonce".to_string())?;
    raw.try_into()
        .map_err(|_| "Nonce must be exactly 32 bytes".to_string())
}

fn decode_mac_32(b64: &str) -> Result<[u8; 32], String> {
    let raw = URL_SAFE_NO_PAD
        .decode(b64.trim())
        .map_err(|_| "Invalid base64url auth proof".to_string())?;
    raw.try_into()
        .map_err(|_| "Auth proof must be exactly 32 bytes".to_string())
}

/// Stateful per-session AES-256-GCM cipher with strictly monotonic 64-bit counters.
#[derive(Debug, Clone)]
pub struct SessionCipher {
    tx_key: [u8; 32],
    rx_key: [u8; 32],
    tx_dir: u8,
    rx_dir: u8,
    tx_counter: u64,
    rx_counter: u64,
}

impl SessionCipher {
    pub fn new(role: PeerRole, keys: &SessionKeys) -> Self {
        match role {
            PeerRole::Pc => Self {
                tx_key: keys.s2c_key,
                rx_key: keys.c2s_key,
                tx_dir: DIR_S2C,
                rx_dir: DIR_C2S,
                tx_counter: 0,
                rx_counter: 0,
            },
            PeerRole::Phone => Self {
                tx_key: keys.c2s_key,
                rx_key: keys.s2c_key,
                tx_dir: DIR_C2S,
                rx_dir: DIR_S2C,
                tx_counter: 0,
                rx_counter: 0,
            },
        }
    }

    pub fn encrypt_inner_frame(&mut self, plaintext: &[u8]) -> io::Result<Vec<u8>> {
        let counter = self.tx_counter;
        self.tx_counter = self
            .tx_counter
            .checked_add(1)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "TX nonce counter exhausted"))?;

        let enc_len = plaintext
            .len()
            .checked_add(GCM_TAG_LEN)
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Encrypted frame overflow"))?;
        let nonce = build_frame_nonce(self.tx_dir, counter);
        let aad = build_frame_aad(enc_len, self.tx_dir);
        let (ct, tag) = crypto_aes_gcm_encrypt(&self.tx_key, &nonce, &aad, plaintext)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        let mut wire = Vec::with_capacity(4 + ct.len() + GCM_TAG_LEN);
        wire.extend_from_slice(&enc_len.to_be_bytes());
        wire.extend_from_slice(&ct);
        wire.extend_from_slice(&tag);
        Ok(wire)
    }

    pub fn decrypt_frame_body(&mut self, enc_len: u32, body: &[u8]) -> io::Result<WireFrame> {
        if body.len() < GCM_TAG_LEN + 2 || body.len() != enc_len as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Encrypted frame body length mismatch",
            ));
        }
        let counter = self.rx_counter;
        let next_counter = self
            .rx_counter
            .checked_add(1)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "RX nonce counter exhausted"))?;

        let split = body.len() - GCM_TAG_LEN;
        let mut tag = [0u8; GCM_TAG_LEN];
        tag.copy_from_slice(&body[split..]);
        let nonce = build_frame_nonce(self.rx_dir, counter);
        let aad = build_frame_aad(enc_len, self.rx_dir);
        let plaintext = crypto_aes_gcm_decrypt(&self.rx_key, &nonce, &aad, &body[..split], &tag)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

        // Advance counter only after authentication succeeds.
        self.rx_counter = next_counter;
        decode_frame_body(plaintext[0], &plaintext[1..])
    }

    pub fn write_json_frame<W: Write>(&mut self, writer: &mut W, msg: &BridgeMessage) -> io::Result<()> {
        let inner = encode_json_body(msg)?;
        let wire = self.encrypt_inner_frame(&inner)?;
        writer.write_all(&wire)?;
        writer.flush()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn write_binary_frame<W: Write>(
        &mut self,
        writer: &mut W,
        header: &serde_json::Value,
        payload: &[u8],
    ) -> io::Result<()> {
        let inner = encode_binary_body(header, payload)?;
        let wire = self.encrypt_inner_frame(&inner)?;
        writer.write_all(&wire)?;
        writer.flush()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn read_frame<R: Read>(&mut self, reader: &mut R) -> io::Result<WireFrame> {
        let mut len_buf = [0u8; 4];
        reader.read_exact(&mut len_buf)?;
        let enc_len = u32::from_be_bytes(len_buf);
        let total = enc_len as usize;
        if !(GCM_TAG_LEN + 2..=MAX_BINARY_FRAME_BYTES + GCM_TAG_LEN).contains(&total) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Encrypted frame length out of bounds",
            ));
        }
        let mut body = vec![0u8; total];
        reader.read_exact(&mut body)?;
        self.decrypt_frame_body(enc_len, &body)
    }
}

/// Stateful incremental encrypted frame reader that preserves partial frame bytes
/// across socket read timeouts (`WouldBlock` / `TimedOut`) so slow transfers never lose sync.
#[derive(Debug, Default)]
pub struct EncryptedFrameReader {
    len_buf: [u8; 4],
    len_pos: usize,
    enc_len: Option<u32>,
    body_buf: Vec<u8>,
    body_pos: usize,
}

impl EncryptedFrameReader {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn poll<R: Read>(
        &mut self,
        reader: &mut R,
        cipher: &mut SessionCipher,
    ) -> io::Result<FramePoll> {
        const CHUNK_CAP: usize = 64 * 1024;
        const MAX_ENC_LEN: usize = MAX_BINARY_FRAME_BYTES + GCM_TAG_LEN;

        if self.enc_len.is_none() {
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
                    let enc_len = u32::from_be_bytes(self.len_buf);
                    let total = enc_len as usize;
                    if !(GCM_TAG_LEN + 2..=MAX_ENC_LEN).contains(&total) {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Encrypted frame length out of bounds",
                        ));
                    }
                    self.enc_len = Some(enc_len);
                    self.body_buf = vec![0u8; total];
                    self.body_pos = 0;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) =>
                {
                    return Ok(FramePoll::WouldBlock);
                }
                Err(e) => return Err(e),
            }
        }

        let enc_len = self.enc_len.expect("enc_len set");
        let total_len = enc_len as usize;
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
                    let frame = cipher.decrypt_frame_body(enc_len, &self.body_buf)?;
                    self.len_pos = 0;
                    self.enc_len = None;
                    self.body_buf.clear();
                    self.body_pos = 0;
                    Ok(FramePoll::Frame(frame))
                } else {
                    Ok(FramePoll::Progress)
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(FramePoll::WouldBlock)
            }
            Err(e) => Err(e),
        }
    }
}

#[derive(Debug)]
pub enum IncomingHandshakeV2 {
    Authenticated {
        phone_name: String,
        bt_mac: Option<String>,
        cipher: SessionCipher,
    },
    OtpPaired {
        phone_name: String,
        bt_mac: Option<String>,
        cipher: SessionCipher,
    },
}

/// Performs PC-side v2 incoming handshake on TCP LAN or Bluetooth RFCOMM:
/// - Accepts `Hello { v: 2, ... }` -> mutual `AuthProof` -> encrypted `SessionCipher`
/// - OR accepts `PairOtpRequest { otp, phone_nonce_b64, ... }` -> encrypted `PairOtpResponse` -> encrypted `SessionCipher`
/// - Rejects v1 or any malformed/mismatched auth immediately with zero plaintext fallback.
pub fn handshake_incoming_v2<S: Read + Write, F>(
    stream: &mut S,
    expected_token: &str,
    pc_device_id: &str,
    pc_name: &str,
    mut try_otp: F,
) -> Result<IncomingHandshakeV2, String>
where
    F: FnMut(&str) -> Option<OtpGrant>,
{
    let frame = read_cleartext_frame(stream).map_err(|e| format!("Handshake read failed: {e}"))?;
    match frame {
        WireFrame::Json(BridgeMessage::Hello {
            v,
            device_id: phone_device_id,
            device_name,
            bt_mac,
            nonce_b64,
        }) => {
            if v != PROTOCOL_VERSION {
                let _ = write_cleartext_json_frame(
                    stream,
                    &BridgeMessage::AuthError {
                        reason: "Protocol v2 required".into(),
                    },
                );
                return Err("Protocol version mismatch (v2 required)".into());
            }
            let phone_nonce = decode_nonce_32(&nonce_b64).inspect_err(|e| {
                let _ = write_cleartext_json_frame(
                    stream,
                    &BridgeMessage::AuthError { reason: e.clone() },
                );
            })?;

            let mut pc_nonce = [0u8; NONCE_BYTES];
            fill_os_random(&mut pc_nonce)?;

            write_cleartext_json_frame(
                stream,
                &BridgeMessage::Hello {
                    v: PROTOCOL_VERSION,
                    device_id: pc_device_id.to_string(),
                    device_name: pc_name.to_string(),
                    bt_mac: None,
                    nonce_b64: URL_SAFE_NO_PAD.encode(pc_nonce),
                },
            )
            .map_err(|e| format!("PC Hello write failed: {e}"))?;

            let keys = derive_session_keys(expected_token, &phone_nonce, &pc_nonce)?;
            let expected_phone_mac = compute_auth_proof(
                &keys.auth_key,
                PeerRole::Phone,
                &phone_nonce,
                &pc_nonce,
                &phone_device_id,
            )?;

            match read_cleartext_frame(stream)
                .map_err(|e| format!("AuthProof read failed: {e}"))?
            {
                WireFrame::Json(BridgeMessage::AuthProof { mac_b64 }) => {
                    let received = decode_mac_32(&mac_b64).inspect_err(|e| {
                        let _ = write_cleartext_json_frame(
                            stream,
                            &BridgeMessage::AuthError { reason: e.clone() },
                        );
                    })?;
                    if !constant_time_eq(&received, &expected_phone_mac) {
                        let _ = write_cleartext_json_frame(
                            stream,
                            &BridgeMessage::AuthError {
                                reason: "Authentication failed".into(),
                            },
                        );
                        return Err("Phone AuthProof verification failed".into());
                    }
                }
                _ => {
                    let _ = write_cleartext_json_frame(
                        stream,
                        &BridgeMessage::AuthError {
                            reason: "Expected auth_proof".into(),
                        },
                    );
                    return Err("Expected AuthProof frame".into());
                }
            }

            let pc_mac = compute_auth_proof(
                &keys.auth_key,
                PeerRole::Pc,
                &phone_nonce,
                &pc_nonce,
                pc_device_id,
            )?;
            write_cleartext_json_frame(
                stream,
                &BridgeMessage::AuthProof {
                    mac_b64: URL_SAFE_NO_PAD.encode(pc_mac),
                },
            )
            .map_err(|e| format!("PC AuthProof write failed: {e}"))?;

            let clean_name = if device_name.trim().is_empty() {
                "Phone".to_string()
            } else {
                device_name.chars().take(64).collect()
            };
            Ok(IncomingHandshakeV2::Authenticated {
                phone_name: clean_name,
                bt_mac,
                cipher: SessionCipher::new(PeerRole::Pc, &keys),
            })
        }
        WireFrame::Json(BridgeMessage::PairOtpRequest {
            otp,
            phone_name,
            bt_mac,
            phone_nonce_b64,
            ..
        }) => {
            let phone_nonce = decode_nonce_32(&phone_nonce_b64).inspect_err(|e| {
                let _ = write_cleartext_json_frame(
                    stream,
                    &BridgeMessage::PairOtpResponse {
                        ok: false,
                        pc_nonce_b64: None,
                        encrypted_token_b64: None,
                        pc_name: None,
                        device_id: None,
                        bt_mac: None,
                        bt_uuid: None,
                        port: None,
                        adb_port: None,
                        reason: Some(e.clone()),
                    },
                );
            })?;
            let clean_otp: String = otp.chars().filter(|c| c.is_ascii_digit()).collect();
            if let Some(grant) = try_otp(&clean_otp) {
                let mut pc_nonce = [0u8; NONCE_BYTES];
                fill_os_random(&mut pc_nonce)?;
                let encrypted_token_b64 =
                    seal_otp_token(&clean_otp, &phone_nonce, &pc_nonce, &grant.token)?;
                let keys = derive_session_keys(&grant.token, &phone_nonce, &pc_nonce)?;

                write_cleartext_json_frame(
                    stream,
                    &BridgeMessage::PairOtpResponse {
                        ok: true,
                        pc_nonce_b64: Some(URL_SAFE_NO_PAD.encode(pc_nonce)),
                        encrypted_token_b64: Some(encrypted_token_b64),
                        pc_name: Some(grant.pc_name),
                        device_id: Some(grant.device_id),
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
                Ok(IncomingHandshakeV2::OtpPaired {
                    phone_name: clean_name,
                    bt_mac,
                    cipher: SessionCipher::new(PeerRole::Pc, &keys),
                })
            } else {
                let _ = write_cleartext_json_frame(
                    stream,
                    &BridgeMessage::PairOtpResponse {
                        ok: false,
                        pc_nonce_b64: None,
                        encrypted_token_b64: None,
                        pc_name: None,
                        device_id: None,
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
            let _ = write_cleartext_json_frame(
                stream,
                &BridgeMessage::AuthError {
                    reason: "Protocol v2 handshake required".into(),
                },
            );
            Err("First frame must be v2 Hello or PairOtpRequest".into())
        }
    }
}

/// Performs PC-side v2 outbound handshake (PC connects to Phone over Wi-Fi/BT/USB).
pub fn handshake_outbound_v2<S: Read + Write>(
    stream: &mut S,
    shared_token: &str,
    pc_device_id: &str,
    pc_name: &str,
) -> Result<SessionCipher, String> {
    let mut pc_nonce = [0u8; NONCE_BYTES];
    fill_os_random(&mut pc_nonce)?;

    write_cleartext_json_frame(
        stream,
        &BridgeMessage::Hello {
            v: PROTOCOL_VERSION,
            device_id: pc_device_id.to_string(),
            device_name: pc_name.to_string(),
            bt_mac: None,
            nonce_b64: URL_SAFE_NO_PAD.encode(pc_nonce),
        },
    )
    .map_err(|e| format!("Outbound Hello write failed: {e}"))?;

    let (phone_device_id, phone_nonce) = match read_cleartext_frame(stream)
        .map_err(|e| format!("Peer Hello read failed: {e}"))?
    {
        WireFrame::Json(BridgeMessage::Hello {
            v,
            device_id,
            nonce_b64,
            ..
        }) => {
            if v != PROTOCOL_VERSION {
                return Err("Peer protocol version mismatch (v2 required)".into());
            }
            (device_id, decode_nonce_32(&nonce_b64)?)
        }
        WireFrame::Json(BridgeMessage::AuthError { reason }) => return Err(reason),
        _ => return Err("Expected v2 Hello from peer".into()),
    };

    let keys = derive_session_keys(shared_token, &phone_nonce, &pc_nonce)?;
    let pc_mac = compute_auth_proof(
        &keys.auth_key,
        PeerRole::Pc,
        &phone_nonce,
        &pc_nonce,
        pc_device_id,
    )?;
    write_cleartext_json_frame(
        stream,
        &BridgeMessage::AuthProof {
            mac_b64: URL_SAFE_NO_PAD.encode(pc_mac),
        },
    )
    .map_err(|e| format!("Outbound AuthProof write failed: {e}"))?;

    let expected_phone_mac = compute_auth_proof(
        &keys.auth_key,
        PeerRole::Phone,
        &phone_nonce,
        &pc_nonce,
        &phone_device_id,
    )?;
    match read_cleartext_frame(stream)
        .map_err(|e| format!("Peer AuthProof read failed: {e}"))?
    {
        WireFrame::Json(BridgeMessage::AuthProof { mac_b64 }) => {
            let received = decode_mac_32(&mac_b64)?;
            if !constant_time_eq(&received, &expected_phone_mac) {
                return Err("Peer AuthProof verification failed".into());
            }
        }
        WireFrame::Json(BridgeMessage::AuthError { reason }) => return Err(reason),
        _ => return Err("Expected AuthProof from peer".into()),
    }

    Ok(SessionCipher::new(PeerRole::Pc, &keys))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn golden_v2_session_crypto_vectors() {
        // Fixed golden inputs mirrored verbatim in docs/PHONE_BRIDGE_PROTOCOL.md for Step 17B Kotlin parity.
        let shared_token = "StartUpBridgeV2GoldenToken_0123456789abcdef";
        let phone_nonce: [u8; 32] = [
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b,
            0x1c, 0x1d, 0x1e, 0x1f,
        ];
        let pc_nonce: [u8; 32] = [
            0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab, 0xac, 0xad,
            0xae, 0xaf, 0xb0, 0xb1, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xbb,
            0xbc, 0xbd, 0xbe, 0xbf,
        ];
        let phone_device_id = "android-pixel-9";
        let pc_device_id = "pc-studio-01";

        let keys = derive_session_keys(shared_token, &phone_nonce, &pc_nonce).unwrap();
        let phone_proof =
            compute_auth_proof(&keys.auth_key, PeerRole::Phone, &phone_nonce, &pc_nonce, phone_device_id)
                .unwrap();
        let pc_proof =
            compute_auth_proof(&keys.auth_key, PeerRole::Pc, &phone_nonce, &pc_nonce, pc_device_id)
                .unwrap();

        let mut phone_cipher = SessionCipher::new(PeerRole::Phone, &keys);
        let mut pc_cipher = SessionCipher::new(PeerRole::Pc, &keys);

        let sample_msg = BridgeMessage::Ping { ts: 1_700_000_000 };
        let mut c2s_wire = Vec::new();
        phone_cipher.write_json_frame(&mut c2s_wire, &sample_msg).unwrap();

        let decoded = pc_cipher.read_frame(&mut Cursor::new(&c2s_wire)).unwrap();
        assert_eq!(decoded, WireFrame::Json(sample_msg));

        // Verify OTP handoff vector
        let otp_key = derive_otp_handoff_key("482916", &phone_nonce, &pc_nonce).unwrap();
        let otp_sealed = seal_otp_token("482916", &phone_nonce, &pc_nonce, shared_token).unwrap();
        let otp_unsealed =
            unseal_otp_token("482916", &phone_nonce, &pc_nonce, &otp_sealed).unwrap();
        assert_eq!(otp_unsealed, shared_token);
        assert!(unseal_otp_token("000000", &phone_nonce, &pc_nonce, &otp_sealed).is_err());

        // Exact byte-level golden vector assertions (mirrored in docs/PHONE_BRIDGE_PROTOCOL.md).
        assert_eq!(
            to_hex(&keys.auth_key),
            "e144b1597a7ac12787e4d767f34f65204a5e7a7c6b873dcae29599694032a88b"
        );
        assert_eq!(
            to_hex(&keys.c2s_key),
            "c2d5af98e846c0c665bacbe4c76b1837ed5eed1588075f5979a8aa410c16ae49"
        );
        assert_eq!(
            to_hex(&keys.s2c_key),
            "54027271e672595e516a052d3dd8b014569aef052604e8a491145cc9d90c9b62"
        );
        assert_eq!(
            to_hex(&phone_proof),
            "0fdae8e7e710bcbcb0e985837af6a0909b78c13672e9e99efea87d5e5c398625"
        );
        assert_eq!(
            to_hex(&pc_proof),
            "79383038dd2f971606eada5935bfed3b94d1220488cb1e1af9ee7f4059198989"
        );
        assert_eq!(
            to_hex(&c2s_wire),
            "000000302947f00304767fbc2686f86db2369aaf485aad5a4732dd6a9d87942ec5d303022b386f020765f4b220084fefe988ff34"
        );
        assert_eq!(
            to_hex(&otp_key),
            "2c0462a06d20446be5e5eef6c9adf87de361ca15a3636b18ff56d37d7d657df1"
        );
        assert_eq!(
            otp_sealed,
            "_tIytJsduR0oyJEysYkmM5dAgHTPXi-_6tg1vYc9mzxd3FKQZ_hHvROjNMYv3TA6_Rh08zCtwOIGcGI"
        );
    }

    #[test]
    fn tampered_ciphertext_and_counter_desync_immediately_fail() {
        let token = "test-shared-256-bit-secret-token-for-gcm-checks";
        let phone_nonce = [0x11u8; 32];
        let pc_nonce = [0x22u8; 32];
        let keys = derive_session_keys(token, &phone_nonce, &pc_nonce).unwrap();

        let mut phone = SessionCipher::new(PeerRole::Phone, &keys);
        let mut pc = SessionCipher::new(PeerRole::Pc, &keys);

        let mut frame0 = Vec::new();
        phone
            .write_json_frame(&mut frame0, &BridgeMessage::Ping { ts: 10 })
            .unwrap();
        let mut frame1 = Vec::new();
        phone
            .write_json_frame(&mut frame1, &BridgeMessage::Ping { ts: 11 })
            .unwrap();

        // Tampered ciphertext byte must fail
        let mut bad = frame0.clone();
        bad[5] ^= 0x01;
        assert!(pc.read_frame(&mut Cursor::new(&bad)).is_err());

        // Out-of-order / skipped counter (frame1 before frame0) must fail
        assert!(pc.read_frame(&mut Cursor::new(&frame1)).is_err());

        // Valid frame0 then frame1 succeeds
        assert_eq!(
            pc.read_frame(&mut Cursor::new(&frame0)).unwrap(),
            WireFrame::Json(BridgeMessage::Ping { ts: 10 })
        );
        assert_eq!(
            pc.read_frame(&mut Cursor::new(&frame1)).unwrap(),
            WireFrame::Json(BridgeMessage::Ping { ts: 11 })
        );

        // Replaying frame1 must fail (counter already advanced)
        assert!(pc.read_frame(&mut Cursor::new(&frame1)).is_err());
    }
}
