//! Native Windows CNG (`bcrypt.dll`) and DPAPI (`crypt32.dll`) crypto primitives.
//! Provides CSPRNG, HMAC-SHA256, HKDF-SHA256 (RFC 5869), AES-256-GCM, and
//! current-user DPAPI sealing with zero external Cargo crate dependencies.

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};

const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
const BCRYPT_ALG_HANDLE_HMAC_FLAG: u32 = 0x0000_0008;
const BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION: u32 = 1;
const STATUS_AUTH_TAG_MISMATCH: i32 = 0xC000_A002u32 as i32;

/// DPAPI flag: never show UI prompts. `CRYPTPROTECT_LOCAL_MACHINE` (0x04) is
/// intentionally omitted so sealed tokens are strictly scoped to the current Windows user.
const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x0000_0001;

pub const AES_256_KEY_LEN: usize = 32;
pub const AES_GCM_NONCE_LEN: usize = 12;
pub const AES_GCM_TAG_LEN: usize = 16;

#[repr(C)]
struct BcryptAuthenticatedCipherModeInfo {
    cb_size: u32,
    dw_info_version: u32,
    pb_nonce: *mut u8,
    cb_nonce: u32,
    pb_auth_data: *mut u8,
    cb_auth_data: u32,
    pb_tag: *mut u8,
    cb_tag: u32,
    pb_mac_context: *mut u8,
    cb_mac_context: u32,
    cb_aad: u32,
    cb_data: u64,
    dw_flags: u32,
}

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenerateKeyPair(alg: *mut c_void, key: *mut *mut c_void, bits: u32, flags: u32)
        -> i32;
    fn BCryptFinalizeKeyPair(key: *mut c_void, flags: u32) -> i32;
    fn BCryptExportKey(
        key: *mut c_void,
        export: *mut c_void,
        kind: *const u16,
        out: *mut u8,
        len: u32,
        used: *mut u32,
        flags: u32,
    ) -> i32;
    fn BCryptImportKeyPair(
        alg: *mut c_void,
        import: *mut c_void,
        kind: *const u16,
        key: *mut *mut c_void,
        input: *const u8,
        len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptSecretAgreement(
        key: *mut c_void,
        peer: *mut c_void,
        secret: *mut *mut c_void,
        flags: u32,
    ) -> i32;
    fn BCryptDeriveKey(
        secret: *mut c_void,
        kdf: *const u16,
        params: *mut c_void,
        out: *mut u8,
        len: u32,
        used: *mut u32,
        flags: u32,
    ) -> i32;
    fn BCryptDestroySecret(secret: *mut c_void) -> i32;
    fn BCryptGenRandom(
        h_algorithm: *mut c_void,
        pb_buffer: *mut u8,
        cb_buffer: u32,
        dw_flags: u32,
    ) -> i32;

    fn BCryptOpenAlgorithmProvider(
        ph_algorithm: *mut *mut c_void,
        psz_alg_id: *const u16,
        psz_implementation: *const u16,
        dw_flags: u32,
    ) -> i32;

    fn BCryptCloseAlgorithmProvider(h_algorithm: *mut c_void, dw_flags: u32) -> i32;

    fn BCryptSetProperty(
        h_object: *mut c_void,
        psz_property: *const u16,
        pb_input: *const u8,
        cb_input: u32,
        dw_flags: u32,
    ) -> i32;

    fn BCryptCreateHash(
        h_algorithm: *mut c_void,
        ph_hash: *mut *mut c_void,
        pb_hash_object: *mut u8,
        cb_hash_object: u32,
        pb_secret: *const u8,
        cb_secret: u32,
        dw_flags: u32,
    ) -> i32;

    fn BCryptHashData(
        h_hash: *mut c_void,
        pb_input: *const u8,
        cb_input: u32,
        dw_flags: u32,
    ) -> i32;

    fn BCryptFinishHash(
        h_hash: *mut c_void,
        pb_output: *mut u8,
        cb_output: u32,
        dw_flags: u32,
    ) -> i32;

    fn BCryptDestroyHash(h_hash: *mut c_void) -> i32;

    fn BCryptGenerateSymmetricKey(
        h_algorithm: *mut c_void,
        ph_key: *mut *mut c_void,
        pb_key_object: *mut u8,
        cb_key_object: u32,
        pb_secret: *const u8,
        cb_secret: u32,
        dw_flags: u32,
    ) -> i32;

    fn BCryptDestroyKey(h_key: *mut c_void) -> i32;

    fn BCryptEncrypt(
        h_key: *mut c_void,
        pb_input: *const u8,
        cb_input: u32,
        p_padding_info: *mut c_void,
        pb_iv: *mut u8,
        cb_iv: u32,
        pb_output: *mut u8,
        cb_output: u32,
        pcb_result: *mut u32,
        dw_flags: u32,
    ) -> i32;

    fn BCryptDecrypt(
        h_key: *mut c_void,
        pb_input: *const u8,
        cb_input: u32,
        p_padding_info: *mut c_void,
        pb_iv: *mut u8,
        cb_iv: u32,
        pb_output: *mut u8,
        cb_output: u32,
        pcb_result: *mut u32,
        dw_flags: u32,
    ) -> i32;
}

#[link(name = "crypt32")]
extern "system" {
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;

    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
}

struct AlgGuard(*mut c_void);
impl Drop for AlgGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = BCryptCloseAlgorithmProvider(self.0, 0);
            }
        }
    }
}

struct HashGuard(*mut c_void);
impl Drop for HashGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = BCryptDestroyHash(self.0);
            }
        }
    }
}

struct KeyGuard(*mut c_void);
impl Drop for KeyGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = BCryptDestroyKey(self.0);
            }
        }
    }
}

struct Agreement(*mut c_void);
impl Drop for Agreement {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                BCryptDestroySecret(self.0);
            }
        }
    }
}

pub struct EphemeralP256 {
    key: KeyGuard,
    provider: AlgGuard,
    pub public: [u8; 65],
}

fn check_cng(status: i32) -> Result<(), String> {
    if status < 0 {
        Err(format!("P-256 operation failed ({status:#x})"))
    } else {
        Ok(())
    }
}
impl EphemeralP256 {
    pub fn generate() -> Result<Self, String> {
        let mut provider = AlgGuard(null_mut());
        let mut key = KeyGuard(null_mut());
        let mut blob = [0u8; 72];
        let mut used = 0;
        unsafe {
            check_cng(BCryptOpenAlgorithmProvider(
                &mut provider.0,
                wide_null("ECDH_P256").as_ptr(),
                null(),
                0,
            ))?;
            check_cng(BCryptGenerateKeyPair(provider.0, &mut key.0, 256, 0))?;
            check_cng(BCryptFinalizeKeyPair(key.0, 0))?;
            check_cng(BCryptExportKey(
                key.0,
                null_mut(),
                wide_null("ECCPUBLICBLOB").as_ptr(),
                blob.as_mut_ptr(),
                72,
                &mut used,
                0,
            ))?;
        }
        if used != 72 || &blob[..8] != b"ECK1\x20\0\0\0" {
            return Err("Unexpected P-256 public blob".into());
        }
        let mut public = [4; 65];
        public[1..].copy_from_slice(&blob[8..]);
        Ok(Self {
            key,
            provider,
            public,
        })
    }

    pub fn agree(&self, peer: &[u8; 65]) -> Result<[u8; 32], String> {
        if peer[0] != 4 {
            return Err("Expected uncompressed SEC1".into());
        }
        let mut blob = [0; 72];
        blob[..8].copy_from_slice(b"ECK1\x20\0\0\0");
        blob[8..].copy_from_slice(&peer[1..]);
        let mut key = KeyGuard(null_mut());
        let mut secret = Agreement(null_mut());
        let mut output = [0u8; 32];
        let mut used = 0;
        unsafe {
            check_cng(BCryptImportKeyPair(
                self.provider.0,
                null_mut(),
                wide_null("ECCPUBLICBLOB").as_ptr(),
                &mut key.0,
                blob.as_ptr(),
                72,
                0,
            ))?;
            check_cng(BCryptSecretAgreement(self.key.0, key.0, &mut secret.0, 0))?;
            check_cng(BCryptDeriveKey(
                secret.0,
                wide_null("TRUNCATE").as_ptr(),
                null_mut(),
                output.as_mut_ptr(),
                32,
                &mut used,
                0,
            ))?;
        }
        if used != 32 {
            return Err("Unexpected raw ECDH length".into());
        }
        output.reverse();
        Ok(output)
    }
}

fn bridge_entropy() -> DataBlob {
    let data = b"startup-phone-bridge-dpapi-v2";
    DataBlob {
        cb_data: data.len() as u32,
        pb_data: data.as_ptr().cast_mut(),
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Fills `buf` with cryptographically secure random bytes from the Windows OS CSPRNG.
pub fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    if buf.is_empty() {
        return Ok(());
    }
    let len = u32::try_from(buf.len()).map_err(|_| "Random buffer too large".to_string())?;
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            buf.as_mut_ptr(),
            len,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status == 0 {
        Ok(())
    } else {
        Err(format!(
            "BCryptGenRandom failed with NTSTATUS 0x{status:08X}"
        ))
    }
}

/// Computes HMAC-SHA256(key, data) via native Windows CNG (`bcrypt.dll`).
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<[u8; 32], String> {
    let alg_name = wide_null("SHA256");
    let mut alg_raw: *mut c_void = null_mut();
    let status = unsafe {
        BCryptOpenAlgorithmProvider(
            &mut alg_raw,
            alg_name.as_ptr(),
            null(),
            BCRYPT_ALG_HANDLE_HMAC_FLAG,
        )
    };
    if status != 0 {
        return Err(format!(
            "BCryptOpenAlgorithmProvider(SHA256/HMAC) failed: 0x{status:08X}"
        ));
    }
    let alg = AlgGuard(alg_raw);

    let key_len = u32::try_from(key.len()).map_err(|_| "HMAC key too large".to_string())?;
    let data_len = u32::try_from(data.len()).map_err(|_| "HMAC data too large".to_string())?;

    let mut hash_raw: *mut c_void = null_mut();
    let status = unsafe {
        BCryptCreateHash(
            alg.0,
            &mut hash_raw,
            null_mut(),
            0,
            if key.is_empty() { null() } else { key.as_ptr() },
            key_len,
            0,
        )
    };
    if status != 0 {
        return Err(format!(
            "BCryptCreateHash(HMAC-SHA256) failed: 0x{status:08X}"
        ));
    }
    let hash = HashGuard(hash_raw);

    if !data.is_empty() {
        let status = unsafe { BCryptHashData(hash.0, data.as_ptr(), data_len, 0) };
        if status != 0 {
            return Err(format!("BCryptHashData failed: 0x{status:08X}"));
        }
    }

    let mut out = [0u8; 32];
    let status = unsafe { BCryptFinishHash(hash.0, out.as_mut_ptr(), 32, 0) };
    if status != 0 {
        return Err(format!("BCryptFinishHash failed: 0x{status:08X}"));
    }
    Ok(out)
}

/// RFC 5869 HKDF-Extract using HMAC-SHA256.
pub fn hkdf_sha256_extract(salt: &[u8], ikm: &[u8]) -> Result<[u8; 32], String> {
    let zero_salt = [0u8; 32];
    let effective_salt = if salt.is_empty() {
        &zero_salt[..]
    } else {
        salt
    };
    hmac_sha256(effective_salt, ikm)
}

/// RFC 5869 HKDF-Expand using HMAC-SHA256 (up to 255 * 32 = 8160 bytes).
pub fn hkdf_sha256_expand(prk: &[u8; 32], info: &[u8], out_len: usize) -> Result<Vec<u8>, String> {
    if out_len == 0 {
        return Ok(Vec::new());
    }
    let blocks = out_len.div_ceil(32);
    if blocks > 255 {
        return Err("HKDF output length exceeds 255 blocks".into());
    }
    let mut okm = Vec::with_capacity(blocks * 32);
    let mut prev: Vec<u8> = Vec::new();
    for counter in 1u8..=(blocks as u8) {
        let mut msg = Vec::with_capacity(prev.len() + info.len() + 1);
        msg.extend_from_slice(&prev);
        msg.extend_from_slice(info);
        msg.push(counter);
        let t = hmac_sha256(prk, &msg)?;
        okm.extend_from_slice(&t);
        prev.clear();
        prev.extend_from_slice(&t);
    }
    okm.truncate(out_len);
    Ok(okm)
}

/// Convenience RFC 5869 HKDF-SHA256 (Extract + Expand).
pub fn hkdf_sha256(
    salt: &[u8],
    ikm: &[u8],
    info: &[u8],
    out_len: usize,
) -> Result<Vec<u8>, String> {
    let prk = hkdf_sha256_extract(salt, ikm)?;
    hkdf_sha256_expand(&prk, info, out_len)
}

fn open_aes_gcm_key(key: &[u8; AES_256_KEY_LEN]) -> Result<(AlgGuard, KeyGuard), String> {
    let alg_name = wide_null("AES");
    let mut alg_raw: *mut c_void = null_mut();
    let status = unsafe { BCryptOpenAlgorithmProvider(&mut alg_raw, alg_name.as_ptr(), null(), 0) };
    if status != 0 {
        return Err(format!(
            "BCryptOpenAlgorithmProvider(AES) failed: 0x{status:08X}"
        ));
    }
    let alg = AlgGuard(alg_raw);

    let prop_name = wide_null("ChainingMode");
    let mode_val = wide_null("ChainingModeGCM");
    let mode_bytes = (mode_val.len() * 2) as u32;
    let status = unsafe {
        BCryptSetProperty(
            alg.0,
            prop_name.as_ptr(),
            mode_val.as_ptr().cast::<u8>(),
            mode_bytes,
            0,
        )
    };
    if status != 0 {
        return Err(format!("BCryptSetProperty(GCM) failed: 0x{status:08X}"));
    }

    let mut key_raw: *mut c_void = null_mut();
    let status = unsafe {
        BCryptGenerateSymmetricKey(
            alg.0,
            &mut key_raw,
            null_mut(),
            0,
            key.as_ptr(),
            AES_256_KEY_LEN as u32,
            0,
        )
    };
    if status != 0 {
        return Err(format!(
            "BCryptGenerateSymmetricKey(AES-256) failed: 0x{status:08X}"
        ));
    }
    Ok((alg, KeyGuard(key_raw)))
}

/// Encrypts `plaintext` with AES-256-GCM using a 12-byte `nonce` and optional `aad`.
/// Returns `(ciphertext, tag_16)`.
pub fn aes_256_gcm_encrypt(
    key: &[u8; AES_256_KEY_LEN],
    nonce: &[u8; AES_GCM_NONCE_LEN],
    aad: &[u8],
    plaintext: &[u8],
) -> Result<(Vec<u8>, [u8; AES_GCM_TAG_LEN]), String> {
    let (_alg, key_guard) = open_aes_gcm_key(key)?;
    let pt_len = u32::try_from(plaintext.len()).map_err(|_| "Plaintext too large".to_string())?;
    let aad_len = u32::try_from(aad.len()).map_err(|_| "AAD too large".to_string())?;

    let mut nonce_copy = *nonce;
    let mut tag = [0u8; AES_GCM_TAG_LEN];
    let mut ciphertext = vec![0u8; plaintext.len()];
    let mut result_len: u32 = 0;

    let mut info = BcryptAuthenticatedCipherModeInfo {
        cb_size: std::mem::size_of::<BcryptAuthenticatedCipherModeInfo>() as u32,
        dw_info_version: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
        pb_nonce: nonce_copy.as_mut_ptr(),
        cb_nonce: AES_GCM_NONCE_LEN as u32,
        pb_auth_data: if aad.is_empty() {
            null_mut()
        } else {
            aad.as_ptr() as *mut u8
        },
        cb_auth_data: aad_len,
        pb_tag: tag.as_mut_ptr(),
        cb_tag: AES_GCM_TAG_LEN as u32,
        pb_mac_context: null_mut(),
        cb_mac_context: 0,
        cb_aad: 0,
        cb_data: 0,
        dw_flags: 0,
    };

    let status = unsafe {
        BCryptEncrypt(
            key_guard.0,
            if plaintext.is_empty() {
                null()
            } else {
                plaintext.as_ptr()
            },
            pt_len,
            (&mut info as *mut BcryptAuthenticatedCipherModeInfo).cast(),
            null_mut(),
            0,
            if ciphertext.is_empty() {
                null_mut()
            } else {
                ciphertext.as_mut_ptr()
            },
            pt_len,
            &mut result_len,
            0,
        )
    };
    if status != 0 {
        return Err(format!("BCryptEncrypt(AES-256-GCM) failed: 0x{status:08X}"));
    }
    ciphertext.truncate(result_len as usize);
    Ok((ciphertext, tag))
}

/// Decrypts `ciphertext` with AES-256-GCM and verifies the 16-byte authentication `tag`.
/// Returns an error immediately if the tag, ciphertext, nonce, or AAD was tampered with.
pub fn aes_256_gcm_decrypt(
    key: &[u8; AES_256_KEY_LEN],
    nonce: &[u8; AES_GCM_NONCE_LEN],
    aad: &[u8],
    ciphertext: &[u8],
    tag: &[u8; AES_GCM_TAG_LEN],
) -> Result<Vec<u8>, String> {
    let (_alg, key_guard) = open_aes_gcm_key(key)?;
    let ct_len = u32::try_from(ciphertext.len()).map_err(|_| "Ciphertext too large".to_string())?;
    let aad_len = u32::try_from(aad.len()).map_err(|_| "AAD too large".to_string())?;

    let mut nonce_copy = *nonce;
    let mut tag_copy = *tag;
    let mut plaintext = vec![0u8; ciphertext.len()];
    let mut result_len: u32 = 0;

    let mut info = BcryptAuthenticatedCipherModeInfo {
        cb_size: std::mem::size_of::<BcryptAuthenticatedCipherModeInfo>() as u32,
        dw_info_version: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
        pb_nonce: nonce_copy.as_mut_ptr(),
        cb_nonce: AES_GCM_NONCE_LEN as u32,
        pb_auth_data: if aad.is_empty() {
            null_mut()
        } else {
            aad.as_ptr() as *mut u8
        },
        cb_auth_data: aad_len,
        pb_tag: tag_copy.as_mut_ptr(),
        cb_tag: AES_GCM_TAG_LEN as u32,
        pb_mac_context: null_mut(),
        cb_mac_context: 0,
        cb_aad: 0,
        cb_data: 0,
        dw_flags: 0,
    };

    let status = unsafe {
        BCryptDecrypt(
            key_guard.0,
            if ciphertext.is_empty() {
                null()
            } else {
                ciphertext.as_ptr()
            },
            ct_len,
            (&mut info as *mut BcryptAuthenticatedCipherModeInfo).cast(),
            null_mut(),
            0,
            if plaintext.is_empty() {
                null_mut()
            } else {
                plaintext.as_mut_ptr()
            },
            ct_len,
            &mut result_len,
            0,
        )
    };
    if status == STATUS_AUTH_TAG_MISMATCH {
        return Err("AES-256-GCM authentication tag mismatch".into());
    }
    if status != 0 {
        return Err(format!("BCryptDecrypt(AES-256-GCM) failed: 0x{status:08X}"));
    }
    plaintext.truncate(result_len as usize);
    Ok(plaintext)
}

/// Protects `plaintext` with Windows DPAPI scoped strictly to the current Windows user
/// (`CRYPTPROTECT_LOCAL_MACHINE` is OFF).
pub fn dpapi_protect_current_user(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    protect_with_entropy(plaintext, &bridge_entropy())
}

fn protect_with_entropy(plaintext: &[u8], entropy: *const DataBlob) -> Result<Vec<u8>, String> {
    let len = u32::try_from(plaintext.len()).map_err(|_| "DPAPI input too large".to_string())?;
    let input = DataBlob {
        cb_data: len,
        pb_data: if plaintext.is_empty() {
            null_mut()
        } else {
            plaintext.as_ptr() as *mut u8
        },
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            null(),
            entropy,
            null_mut(),
            null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(format!(
            "CryptProtectData failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let result = if output.pb_data.is_null() || output.cb_data == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() }
    };
    if !output.pb_data.is_null() {
        unsafe {
            LocalFree(output.pb_data.cast());
        }
    }
    Ok(result)
}

/// Unprotects a Windows DPAPI blob created by `dpapi_protect_current_user`.
pub fn dpapi_unprotect_current_user(ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    unprotect_with_entropy(ciphertext, &bridge_entropy())
}

pub fn open_bridge_token(ciphertext: &[u8]) -> Result<(Vec<u8>, bool), String> {
    dpapi_unprotect_current_user(ciphertext)
        .map(|v| (v, false))
        .or_else(|_| unprotect_with_entropy(ciphertext, null()).map(|v| (v, true)))
}

fn unprotect_with_entropy(ciphertext: &[u8], entropy: *const DataBlob) -> Result<Vec<u8>, String> {
    if ciphertext.is_empty() {
        return Err("Empty DPAPI blob".into());
    }
    let len = u32::try_from(ciphertext.len()).map_err(|_| "DPAPI blob too large".to_string())?;
    let input = DataBlob {
        cb_data: len,
        pb_data: ciphertext.as_ptr() as *mut u8,
    };
    let mut output = DataBlob {
        cb_data: 0,
        pb_data: null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            null_mut(),
            entropy,
            null_mut(),
            null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(format!(
            "CryptUnprotectData failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let result = if output.pb_data.is_null() || output.cb_data == 0 {
        Vec::new()
    } else {
        unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec() }
    };
    if !output.pb_data.is_null() {
        unsafe {
            LocalFree(output.pb_data.cast());
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_to_bytes(hex: &str) -> Vec<u8> {
        let clean: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
        (0..clean.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn csprng_produces_nonzero_distinct_entropy() {
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        fill_random(&mut a).unwrap();
        fill_random(&mut b).unwrap();
        assert!(a.iter().any(|&x| x != 0), "CSPRNG returned all zeros");
        assert!(b.iter().any(|&x| x != 0), "CSPRNG returned all zeros");
        assert_ne!(a, b, "CSPRNG returned identical 256-bit buffers");
    }

    #[test]
    fn hmac_sha256_matches_rfc4231_test_case_2() {
        // RFC 4231 Section 4.3 Test Case 2
        let key = b"Jefe";
        let data = b"what do ya want for nothing?";
        let expected =
            hex_to_bytes("5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        let got = hmac_sha256(key, data).unwrap();
        assert_eq!(got.as_slice(), expected.as_slice());
    }

    #[test]
    fn hkdf_sha256_matches_rfc5869_test_case_1() {
        // RFC 5869 Appendix A.1
        let ikm = hex_to_bytes("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b");
        let salt = hex_to_bytes("000102030405060708090a0b0c");
        let info = hex_to_bytes("f0f1f2f3f4f5f6f7f8f9");
        let expected_okm = hex_to_bytes(
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865",
        );
        let okm = hkdf_sha256(&salt, &ikm, &info, 42).unwrap();
        assert_eq!(okm, expected_okm);
    }

    #[test]
    fn aes_256_gcm_roundtrip_and_tamper_rejection() {
        // NIST SP 800-38D Test Case 16 (256-bit key, 96-bit IV, 128-bit tag, AAD + PT)
        let key: [u8; 32] =
            hex_to_bytes("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308")
                .try_into()
                .unwrap();
        let nonce: [u8; 12] = hex_to_bytes("cafebabefacedbaddecaf888").try_into().unwrap();
        let aad = hex_to_bytes("feedfacedeadbeeffeedfacedeadbeefabaddad2");
        let pt = hex_to_bytes(
            "d9313225f88406e5a55909c5aff5269a86a7a9531534f7da2e4c303d8a318a72\
             1c3c0c95956809532fcf0e2449a6b525b16aedf5aa0de657ba637b39",
        );
        let expected_ct = hex_to_bytes(
            "522dc1f099567d07f47f37a32a84427d643a8cdcbfe5c0c97598a2bd2555d1aa\
             8cb08e48590dbb3da7b08b1056828838c5f61e6393ba7a0abcc9f662",
        );
        let expected_tag = hex_to_bytes("76fc6ece0f4e1768cddf8853bb2d551b");

        let (ct, tag) = aes_256_gcm_encrypt(&key, &nonce, &aad, &pt).unwrap();
        assert_eq!(ct, expected_ct);
        assert_eq!(tag.as_slice(), expected_tag.as_slice());

        let dec = aes_256_gcm_decrypt(&key, &nonce, &aad, &ct, &tag).unwrap();
        assert_eq!(dec, pt);

        // Tampered ciphertext must fail
        let mut bad_ct = ct.clone();
        bad_ct[0] ^= 0x01;
        assert!(aes_256_gcm_decrypt(&key, &nonce, &aad, &bad_ct, &tag).is_err());

        // Tampered tag must fail
        let mut bad_tag = tag;
        bad_tag[15] ^= 0x80;
        assert!(aes_256_gcm_decrypt(&key, &nonce, &aad, &ct, &bad_tag).is_err());

        // Tampered AAD must fail
        let mut bad_aad = aad.clone();
        bad_aad[0] ^= 0xFF;
        assert!(aes_256_gcm_decrypt(&key, &nonce, &bad_aad, &ct, &tag).is_err());
    }

    #[test]
    fn ephemeral_p256_and_legacy_entropy() {
        use super::*;
        let a = EphemeralP256::generate().unwrap();
        let b = EphemeralP256::generate().unwrap();
        assert_eq!(a.agree(&b.public).unwrap(), b.agree(&a.public).unwrap());
        assert!(a.agree(&[0; 65]).is_err());
        let old = protect_with_entropy(b"legacy", null()).unwrap();
        assert_eq!(open_bridge_token(&old).unwrap(), (b"legacy".to_vec(), true));
        let new = dpapi_protect_current_user(b"legacy").unwrap();
        assert!(unprotect_with_entropy(&new, null()).is_err());
        assert!(!open_bridge_token(&new).unwrap().1);
    }
    #[test]
    fn bridge_migrates_legacy_dpapi_once() {
        use super::*;
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("phone_bridge.json");
        let token = URL_SAFE_NO_PAD.encode([7u8; 32]);
        let legacy = protect_with_entropy(token.as_bytes(), null()).unwrap();
        let disk = serde_json::json!({"device_id":"test","port":47821,"adb_port":47822,"token_dpapi":URL_SAFE_NO_PAD.encode(legacy)});
        std::fs::write(&path, disk.to_string()).unwrap();
        crate::phone_bridge::PhoneBridge::load(dir.path());
        let saved = std::fs::read(&path).unwrap();
        let disk: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        let blob = URL_SAFE_NO_PAD
            .decode(disk["token_dpapi"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            open_bridge_token(&blob).unwrap(),
            (token.into_bytes(), false)
        );
        crate::phone_bridge::PhoneBridge::load(dir.path());
        assert_eq!(std::fs::read(path).unwrap(), saved);
    }

    #[test]
    fn dpapi_current_user_roundtrip_and_tamper_rejection() {
        let secret = b"super-secret-256-bit-pairing-token-for-dpapi-test";
        let sealed = dpapi_protect_current_user(secret).unwrap();
        assert_ne!(sealed, secret);
        assert!(!sealed.is_empty());

        let restored = dpapi_unprotect_current_user(&sealed).unwrap();
        assert_eq!(restored, secret);

        let mut corrupted = sealed.clone();
        let last = corrupted.len() - 1;
        corrupted[last] ^= 0xFF;
        assert!(dpapi_unprotect_current_user(&corrupted).is_err());
    }
}
