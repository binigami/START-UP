//! Phone Bridge v2 session cryptography:
//! - Mutual HKDF-SHA256 + HMAC-SHA256 challenge-response handshake (zero plaintext token on wire)
//! - Encrypted 6-digit OTP token handoff (`startup-otp-v3`)
//! - Per-frame AES-256-GCM authenticated encryption with monotonic 64-bit counters and AAD
//! - Incremental `EncryptedFrameReader` that preserves partial frames across socket timeouts.

use super::{
    pairing::fill_os_random,
    protocol::{
        constant_time_eq, decode_frame_body, encode_binary_body, encode_json_body,
        read_cleartext_frame, write_cleartext_json_frame, BridgeMessage, FramePoll, WireFrame,
        MAX_BINARY_FRAME_BYTES, PROTOCOL_VERSION,
    },
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::io::{self, Read, Write};

pub const BRIDGE_V2_INFO: &[u8] = b"startup-bridge-v2";
pub const NONCE_BYTES: usize = 32;
pub const GCM_NONCE_LEN: usize = 12;
pub const GCM_TAG_LEN: usize = 16;

/// Direction byte encoded as byte 0 of the 12-byte AES-GCM nonce and byte 4 of AAD.
pub const DIR_C2S: u8 = 0x01; // Phone -> PC
pub const DIR_S2C: u8 = 0x02; // PC -> Phone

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

fn crypto_hkdf_sha256(
    salt: &[u8],
    ikm: &[u8],
    info: &[u8],
    out_len: usize,
) -> Result<Vec<u8>, String> {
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

struct OtpKeys {
    auth: [u8; 32],
    enc: [u8; 32],
    transcript: Vec<u8>,
}

impl OtpKeys {
    fn derive(
        secret: &[u8; 32],
        digits: &str,
        phone: &[u8; 65],
        pc: &[u8; 65],
        pn: &[u8; 32],
        cn: &[u8; 32],
    ) -> Result<Self, String> {
        let salt = [pn.as_slice(), cn].concat();
        let mut ikm = [secret.as_slice(), digits.as_bytes()].concat();
        let result = crypto_hkdf_sha256(&salt, &ikm, b"startup-otp-v3", 64);
        ikm.fill(0);
        let mut okm = result?;
        let mut keys = Self {
            auth: [0; 32],
            enc: [0; 32],
            transcript: [phone.as_slice(), pc, &salt].concat(),
        };
        keys.auth.copy_from_slice(&okm[..32]);
        keys.enc.copy_from_slice(&okm[32..]);
        okm.fill(0);
        Ok(keys)
    }
    fn proof(&self, role: PeerRole) -> Result<[u8; 32], String> {
        let label: &[u8] = match role {
            PeerRole::Phone => b"phone-otp-proof-v3",
            PeerRole::Pc => b"pc-otp-proof-v3",
        };
        crypto_hmac_sha256(&self.auth, &[label, &self.transcript].concat())
    }
    fn accepts(&self, proof: &[u8]) -> bool {
        self.proof(PeerRole::Phone)
            .is_ok_and(|expected| constant_time_eq(&expected, proof))
    }
    fn seal(&self, nonce: &[u8; 12], token: &[u8]) -> Result<Vec<u8>, String> {
        let aad = [b"startup-otp-grant-v3".as_slice(), &self.transcript[..130]].concat();
        let (mut ct, tag) = crypto_aes_gcm_encrypt(&self.enc, nonce, &aad, token)?;
        ct.extend_from_slice(&tag);
        Ok(ct)
    }
}
impl Drop for OtpKeys {
    fn drop(&mut self) {
        self.auth.fill(0);
        self.enc.fill(0);
    }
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
    pub peer_id: String,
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
                peer_id: String::new(),
                tx_key: keys.s2c_key,
                rx_key: keys.c2s_key,
                tx_dir: DIR_S2C,
                rx_dir: DIR_C2S,
                tx_counter: 0,
                rx_counter: 0,
            },
            PeerRole::Phone => Self {
                peer_id: String::new(),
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
        self.tx_counter = self.tx_counter.checked_add(1).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "TX nonce counter exhausted")
        })?;

        let enc_len = plaintext
            .len()
            .checked_add(GCM_TAG_LEN)
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "Encrypted frame overflow")
            })?;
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
        let next_counter = self.rx_counter.checked_add(1).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "RX nonce counter exhausted")
        })?;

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

    pub fn write_json_frame<W: Write>(
        &mut self,
        writer: &mut W,
        msg: &BridgeMessage,
    ) -> io::Result<()> {
        let inner = encode_json_body(msg)?;
        let wire = self.encrypt_inner_frame(&inner)?;
        writer.write_all(&wire)?;
        writer.flush()
    }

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
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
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
                    io::ErrorKind::WouldBlock
                        | io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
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
        peer_id: String,
        phone_name: String,
        bt_mac: Option<String>,
        cipher: SessionCipher,
    },
    OtpPaired {
        peer_id: String,
        phone_name: String,
        bt_mac: Option<String>,
        cipher: SessionCipher,
    },
}

/// Performs PC-side v2 incoming handshake on TCP LAN or Bluetooth RFCOMM:
/// - Accepts `Hello { v: 2, ... }` -> mutual `AuthProof` -> encrypted `SessionCipher`
/// - OR accepts `PairOtpInit v3 with authenticated proof` -> encrypted `PairOtpResponse` -> encrypted `SessionCipher`
/// - Rejects v1 or any malformed/mismatched auth immediately with zero plaintext fallback.
pub fn handshake_incoming_v2<S: Read + Write, F>(
    stream: &mut S,
    expected_token: &str,
    pc_device_id: &str,
    pc_name: &str,
    mut try_otp: F,
) -> Result<IncomingHandshakeV2, String>
where
    F: FnMut(&dyn Fn(&str) -> bool) -> Option<String>,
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

            match read_cleartext_frame(stream).map_err(|e| format!("AuthProof read failed: {e}"))? {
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
                peer_id: phone_device_id,
                phone_name: clean_name,
                bt_mac,
                cipher: SessionCipher::new(PeerRole::Pc, &keys),
            })
        }
        #[cfg(windows)]
        WireFrame::Json(BridgeMessage::PairOtpInit {
            v: 3,
            device_id,
            device_name,
            phone_pub_b64,
            phone_nonce_b64,
        }) if !device_id.trim().is_empty() && device_id.len() <= 256 => {
            let phone: [u8; 65] = URL_SAFE_NO_PAD
                .decode(phone_pub_b64)
                .map_err(|_| "Invalid phone key")?
                .try_into()
                .map_err(|_| "Invalid key length")?;
            let pn = decode_nonce_32(&phone_nonce_b64)?;
            let pc = crate::platform::windows::crypto::EphemeralP256::generate()?;
            let mut secret = pc.agree(&phone)?;
            let mut cn = [0; 32];
            fill_os_random(&mut cn)?;
            write_cleartext_json_frame(
                stream,
                &BridgeMessage::PairOtpChallenge {
                    v: 3,
                    pc_device_id: pc_device_id.into(),
                    pc_name: pc_name.into(),
                    pc_pub_b64: URL_SAFE_NO_PAD.encode(pc.public),
                    pc_nonce_b64: URL_SAFE_NO_PAD.encode(cn),
                },
            )
            .map_err(|e| e.to_string())?;
            let WireFrame::Json(BridgeMessage::PairOtpVerify { proof_b64 }) =
                read_cleartext_frame(stream).map_err(|e| e.to_string())?
            else {
                return Err("Missing OTP proof".into());
            };
            let proof = decode_mac_32(&proof_b64).ok();
            let accepted = std::cell::OnceCell::new();
            let token = try_otp(&|digits| {
                let Ok(keys) = OtpKeys::derive(&secret, digits, &phone, &pc.public, &pn, &cn)
                else {
                    return false;
                };
                proof.as_ref().is_some_and(|p| keys.accepts(p)) && accepted.set(keys).is_ok()
            });
            secret.fill(0);
            let (Some(token), Some(keys)) = (token, accepted.into_inner()) else {
                let _ = write_cleartext_json_frame(
                    stream,
                    &BridgeMessage::PairOtpResponse {
                        ok: false,
                        sealed_token_b64: None,
                        nonce_b64: None,
                        pc_proof_b64: None,
                    },
                );
                return Err("OTP verification failed".into());
            };
            let mut nonce = [0; 12];
            fill_os_random(&mut nonce)?;
            let raw = URL_SAFE_NO_PAD
                .decode(&token)
                .map_err(|_| "Invalid token")?;
            let sealed = keys.seal(&nonce, &raw)?;
            write_cleartext_json_frame(
                stream,
                &BridgeMessage::PairOtpResponse {
                    ok: true,
                    sealed_token_b64: Some(URL_SAFE_NO_PAD.encode(sealed)),
                    nonce_b64: Some(URL_SAFE_NO_PAD.encode(nonce)),
                    pc_proof_b64: Some(URL_SAFE_NO_PAD.encode(keys.proof(PeerRole::Pc)?)),
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(IncomingHandshakeV2::OtpPaired {
                peer_id: device_id,
                phone_name: device_name.chars().take(64).collect(),
                bt_mac: None,
                cipher: SessionCipher::new(PeerRole::Pc, &derive_session_keys(&token, &pn, &cn)?),
            })
        }
        _ => {
            let _ = write_cleartext_json_frame(
                stream,
                &BridgeMessage::AuthError {
                    reason: "Protocol v2 handshake required".into(),
                },
            );
            Err("First frame must be v2 Hello or PairOtpInit v3".into())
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

    let (phone_device_id, phone_nonce) =
        match read_cleartext_frame(stream).map_err(|e| format!("Peer Hello read failed: {e}"))? {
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
    match read_cleartext_frame(stream).map_err(|e| format!("Peer AuthProof read failed: {e}"))? {
        WireFrame::Json(BridgeMessage::AuthProof { mac_b64 }) => {
            let received = decode_mac_32(&mac_b64)?;
            if !constant_time_eq(&received, &expected_phone_mac) {
                return Err("Peer AuthProof verification failed".into());
            }
        }
        WireFrame::Json(BridgeMessage::AuthError { reason }) => return Err(reason),
        _ => return Err("Expected AuthProof from peer".into()),
    }

    let mut cipher = SessionCipher::new(PeerRole::Pc, &keys);
    cipher.peer_id = phone_device_id;
    Ok(cipher)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn to_hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn golden_v2_kotlin_parity_roundtrip() {
        let vectors: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/vectors/phone_bridge_v2.json"))
                .unwrap();
        let header = serde_json::json!({"index":0,"transfer_id":"beam-1","type":"file_beam_chunk"});
        assert_eq!(
            vectors["file_beam_chunk_header"],
            to_hex(&serde_json::to_vec(&header).unwrap())
        );
        assert_eq!(
            vectors["file_beam_chunk_frame"],
            to_hex(
                &crate::phone_bridge::protocol::encode_binary_body(&header, &[0, 1, 255]).unwrap()
            )
        );
        golden_otp_v3();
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
        let phone_proof = compute_auth_proof(
            &keys.auth_key,
            PeerRole::Phone,
            &phone_nonce,
            &pc_nonce,
            phone_device_id,
        )
        .unwrap();
        let pc_proof = compute_auth_proof(
            &keys.auth_key,
            PeerRole::Pc,
            &phone_nonce,
            &pc_nonce,
            pc_device_id,
        )
        .unwrap();

        let mut chunk_wire = Vec::new();
        SessionCipher::new(PeerRole::Phone, &keys)
            .write_binary_frame(&mut chunk_wire, &header, &[0, 1, 255])
            .unwrap();
        assert_eq!(vectors["file_beam_chunk_c2s_wire_0"], to_hex(&chunk_wire));
        assert_eq!(
            SessionCipher::new(PeerRole::Pc, &keys)
                .read_frame(&mut Cursor::new(chunk_wire))
                .unwrap(),
            WireFrame::Binary {
                header,
                payload: vec![0, 1, 255]
            }
        );
        let mut phone_cipher = SessionCipher::new(PeerRole::Phone, &keys);
        let mut pc_cipher = SessionCipher::new(PeerRole::Pc, &keys);

        let sample_msg = BridgeMessage::Ping { ts: 1_700_000_000 };
        let mut c2s_wire = Vec::new();
        phone_cipher
            .write_json_frame(&mut c2s_wire, &sample_msg)
            .unwrap();

        let decoded = pc_cipher.read_frame(&mut Cursor::new(&c2s_wire)).unwrap();
        assert_eq!(decoded, WireFrame::Json(sample_msg));

        // Exact byte-level golden vector assertions (mirrored in docs/PHONE_BRIDGE_PROTOCOL.md).
        assert_eq!(
            to_hex(&keys.auth_key),
            vectors["auth_key"].as_str().unwrap()
        );
        assert_eq!(to_hex(&keys.c2s_key), vectors["c2s_key"].as_str().unwrap());
        assert_eq!(to_hex(&keys.s2c_key), vectors["s2c_key"].as_str().unwrap());
        assert_eq!(
            to_hex(&phone_proof),
            vectors["phone_proof"].as_str().unwrap()
        );
        assert_eq!(to_hex(&pc_proof), vectors["pc_proof"].as_str().unwrap());
        assert_eq!(to_hex(&c2s_wire), vectors["c2s_frame_0"].as_str().unwrap());
    }

    #[cfg(windows)]
    #[test]
    fn enrollment_v3_over_loopback_promotes_to_encrypted_session() {
        use crate::platform::windows::crypto::EphemeralP256;
        use std::net::{TcpListener, TcpStream};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let token = [0x35u8; 32];
        let timeout = Some(std::time::Duration::from_secs(5));
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(timeout).unwrap();
            let result = handshake_incoming_v2(&mut socket, "unused", "pc", "PC", |verify| {
                verify("048201").then(|| URL_SAFE_NO_PAD.encode(token))
            })
            .unwrap();
            let IncomingHandshakeV2::OtpPaired {
                peer_id,
                mut cipher,
                ..
            } = result
            else {
                panic!()
            };
            assert_eq!(peer_id, "phone");
            assert_eq!(
                cipher.read_frame(&mut socket).unwrap(),
                WireFrame::Json(BridgeMessage::Ping { ts: 90 })
            );
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.set_read_timeout(timeout).unwrap();
        let phone = EphemeralP256::generate().unwrap();
        let pn = [1; 32];
        write_cleartext_json_frame(
            &mut client,
            &BridgeMessage::PairOtpInit {
                v: 3,
                device_id: "phone".into(),
                device_name: "Phone".into(),
                phone_pub_b64: URL_SAFE_NO_PAD.encode(phone.public),
                phone_nonce_b64: URL_SAFE_NO_PAD.encode(pn),
            },
        )
        .unwrap();
        let WireFrame::Json(BridgeMessage::PairOtpChallenge {
            v: 3,
            pc_pub_b64,
            pc_nonce_b64,
            ..
        }) = read_cleartext_frame(&mut client).unwrap()
        else {
            panic!()
        };
        let pc = URL_SAFE_NO_PAD
            .decode(pc_pub_b64)
            .unwrap()
            .try_into()
            .unwrap();
        let cn = decode_nonce_32(&pc_nonce_b64).unwrap();
        let keys = OtpKeys::derive(
            &phone.agree(&pc).unwrap(),
            "048201",
            &phone.public,
            &pc,
            &pn,
            &cn,
        )
        .unwrap();
        write_cleartext_json_frame(
            &mut client,
            &BridgeMessage::PairOtpVerify {
                proof_b64: URL_SAFE_NO_PAD.encode(keys.proof(PeerRole::Phone).unwrap()),
            },
        )
        .unwrap();
        let WireFrame::Json(BridgeMessage::PairOtpResponse {
            ok: true,
            nonce_b64: Some(n),
            sealed_token_b64: Some(grant),
            pc_proof_b64: Some(proof),
        }) = read_cleartext_frame(&mut client).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            decode_mac_32(&proof).unwrap(),
            keys.proof(PeerRole::Pc).unwrap()
        );
        let sealed = URL_SAFE_NO_PAD.decode(grant).unwrap();
        let nonce = URL_SAFE_NO_PAD.decode(n).unwrap().try_into().unwrap();
        let aad = [b"startup-otp-grant-v3".as_slice(), &phone.public, &pc].concat();
        let raw = crypto_aes_gcm_decrypt(
            &keys.enc,
            &nonce,
            &aad,
            &sealed[..32],
            sealed[32..].try_into().unwrap(),
        )
        .unwrap();
        assert_eq!(raw, token);
        let session = derive_session_keys(&URL_SAFE_NO_PAD.encode(raw), &pn, &cn).unwrap();
        SessionCipher::new(PeerRole::Phone, &session)
            .write_json_frame(&mut client, &BridgeMessage::Ping { ts: 90 })
            .unwrap();
        server.join().unwrap();
    }

    #[test]
    fn golden_otp_v3() {
        let vectors: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/vectors/phone_bridge_v2.json"))
                .unwrap();
        fn bytes<const N: usize>(h: &str) -> [u8; N] {
            std::array::from_fn(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        }
        let make = |otp| {
            OtpKeys::derive(&bytes("4fe243908f378aa1c2a69538822e6ed908c3225d8692575507c649901245150a"),otp,&bytes("04515c3d6eb9e396b904d3feca7f54fdcd0cc1e997bf375dca515ad0a6c3b4035f4536be3a50f318fbf9a5475902a221502bef0d57e08c53b2cc0a56f17d9f9354"),&bytes("041f140146bfb1b251f84f4ddbe0d4cdcfd77afd984a9520e35794021f8312bb9eec995a08b1fa7704df3dcc0b50a9665263fb7711f95f9f8a449c5096e47c892b"),&bytes("4142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f60"),&bytes("6162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f80")).unwrap()
        };
        let k = make("482916");
        assert_eq!(
            to_hex(&k.auth),
            "fecd057b2cab472d31f9397696bd34254d8a8f3430d2de1645c1c02045c6e96c"
        );
        assert_eq!(
            to_hex(&k.enc),
            "e5aa4ed62c46e33ea97c8292ac934adc0de843b806ae9cab337b47def228b048"
        );
        let mut proof = k.proof(PeerRole::Phone).unwrap();
        assert_eq!(
            to_hex(&proof),
            "168d51ee8d88b268c517421e2fb28837b70df16daa07adb5bcdc05fe14e08c21"
        );
        assert!(k.accepts(&proof));
        assert!(!make("482917").accepts(&proof));
        proof[0] ^= 1;
        assert!(!k.accepts(&proof));
        assert_eq!(
            to_hex(&k.proof(PeerRole::Pc).unwrap()),
            "066a51e9127a630a8ff80825111f935f4dc0f06ddde4dd23a2cb0e06bf06ef47"
        );
        assert_eq!(
            to_hex(
                &k.seal(
                    &bytes("8182838485868788898a8b8c"),
                    &bytes::<32>(
                        "8d8e8f909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabac"
                    )
                )
                .unwrap()
            ),
            vectors["otp_v3_grant"].as_str().unwrap()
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
