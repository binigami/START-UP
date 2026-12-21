//! Windows OS CSPRNG wrapper backed by `BCryptGenRandom` (zero external crate dependencies).

use std::ptr::null_mut;

const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptGenRandom(
        h_algorithm: *mut std::ffi::c_void,
        pb_buffer: *mut u8,
        cb_buffer: u32,
        dw_flags: u32,
    ) -> i32;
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
        Err(format!("BCryptGenRandom failed with NTSTATUS 0x{status:08X}"))
    }
}

#[cfg(test)]
mod tests {
    use super::fill_random;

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
}
