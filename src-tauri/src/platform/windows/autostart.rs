//! Windows-only per-user Startup Registry helper (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
//! Never writes to the Registry unless the user explicitly toggles `start_with_windows` in Settings.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "StartUpNotch";

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was returned by `RegOpenKeyExW` and is closed once here.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Formats an executable path as a safely quoted Windows `Run` command value.
pub(crate) fn format_run_command(exe: &Path) -> Result<String, String> {
    let raw = exe
        .to_str()
        .ok_or_else(|| "Executable path is not valid UTF-8".to_string())?
        .trim();
    if raw.is_empty() {
        return Err("Executable path is empty".to_string());
    }
    if raw.contains(['"', '\0', '\r', '\n']) {
        return Err("Executable path contains unsupported characters".to_string());
    }
    Ok(format!("\"{raw}\""))
}

/// Pure helper comparing a stored Registry `Run` value against the expected quoted exe command.
pub(crate) fn matches_run_command(stored: &str, expected: &str) -> bool {
    let a = stored.trim_end_matches('\0').trim();
    let b = expected.trim_end_matches('\0').trim();
    !a.is_empty() && a.eq_ignore_ascii_case(b)
}

/// Safely reads whether the `StartUpNotch` HKCU Run entry is currently present and points
/// to this exact executable (quoted). Never creates keys if the Registry key or value is absent.
pub(crate) fn is_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Ok(expected) = format_run_command(&exe) else {
        return false;
    };
    let subkey = wide_null(RUN_SUBKEY);
    let value_name = wide_null(VALUE_NAME);
    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: valid NUL-terminated UTF-16 subkey pointer and stack out-pointer.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS || hkey.is_null() {
        return false;
    }
    let _guard = RegKeyGuard(hkey);
    let mut reg_type: u32 = 0;
    let mut byte_len: u32 = 0;
    // SAFETY: querying value type and byte length with null data buffer is valid per Win32 docs.
    let query = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if query != ERROR_SUCCESS || reg_type != REG_SZ || !(4..=8192).contains(&byte_len) {
        return false;
    }
    let mut wide_buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let mut read_len = (wide_buf.len() * 2) as u32;
    let read_status = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            wide_buf.as_mut_ptr().cast::<u8>(),
            &mut read_len,
        )
    };
    if read_status != ERROR_SUCCESS || reg_type != REG_SZ {
        return false;
    }
    let units = (read_len as usize / 2).min(wide_buf.len());
    let stored = String::from_utf16_lossy(&wide_buf[..units]);
    matches_run_command(&stored, &expected)
}

/// Writes or removes the `StartUpNotch` entry under `HKCU\...\Run`.
/// Uses `RegCreateKeyExW` on enable so fresh Windows profiles without `...\Run` succeed,
/// and treats missing key/value as `Ok(())` on disable.
pub(crate) fn set_enabled(enabled: bool) -> Result<(), String> {
    let subkey = wide_null(RUN_SUBKEY);
    let value_name = wide_null(VALUE_NAME);
    let mut hkey: HKEY = std::ptr::null_mut();

    if enabled {
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE | KEY_QUERY_VALUE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS || hkey.is_null() {
            return Err(format!(
                "Could not open or create Windows Startup registry key (error {status})."
            ));
        }
        let _guard = RegKeyGuard(hkey);

        let exe = std::env::current_exe()
            .map_err(|e| format!("Could not resolve app executable path: {e}"))?;
        let command = format_run_command(&exe)?;
        let data_wide = wide_null(&command);
        let byte_len = u32::try_from(data_wide.len().saturating_mul(2))
            .map_err(|_| "Startup command exceeds Registry size limit.".to_string())?;
        // SAFETY: `data_wide` is a NUL-terminated UTF-16 buffer of exact byte length `byte_len`.
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                data_wide.as_ptr() as *const u8,
                byte_len,
            )
        };
        if set_status != ERROR_SUCCESS {
            return Err(format!(
                "Could not enable Start with Windows (registry error {set_status})."
            ));
        }
        if !is_enabled() {
            return Err("Start with Windows registry entry could not be verified.".into());
        }
    } else {
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(());
        }
        if status != ERROR_SUCCESS || hkey.is_null() {
            return Err(format!(
                "Could not open Windows Startup registry key (error {status})."
            ));
        }
        let _guard = RegKeyGuard(hkey);
        // SAFETY: valid open key handle and NUL-terminated UTF-16 value name.
        let del_status = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
        if del_status != ERROR_SUCCESS && del_status != ERROR_FILE_NOT_FOUND {
            return Err(format!(
                "Could not disable Start with Windows (registry error {del_status})."
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn quotes_standard_and_spaced_executable_paths() {
        let plain = PathBuf::from(r"C:\Apps\startup.exe");
        assert_eq!(
            format_run_command(&plain).unwrap(),
            r#""C:\Apps\startup.exe""#
        );

        let spaced = PathBuf::from(r"C:\Users\Jane Doe\AppData\Local\Start Up Notch\startup.exe");
        assert_eq!(
            format_run_command(&spaced).unwrap(),
            r#""C:\Users\Jane Doe\AppData\Local\Start Up Notch\startup.exe""#
        );
    }

    #[test]
    fn rejects_empty_and_malformed_executable_paths() {
        assert!(format_run_command(Path::new("")).is_err());
        assert!(format_run_command(Path::new("   ")).is_err());
        assert!(format_run_command(Path::new("C:\\Bad\"Path\\startup.exe")).is_err());
        assert!(format_run_command(Path::new("C:\\Bad\nPath\\startup.exe")).is_err());
        assert!(format_run_command(Path::new("C:\\Bad\0Path\\startup.exe")).is_err());
    }

    #[test]
    fn matches_run_command_verifies_exact_quoted_exe_readback() {
        let expected = r#""C:\Program Files\Start Up Notch\startup.exe""#;
        assert!(matches_run_command(expected, expected));
        assert!(matches_run_command(
            "\"c:\\program files\\start up notch\\startup.exe\"\0",
            expected
        ));
        assert!(!matches_run_command(
            r#""C:\Other\startup.exe""#,
            expected
        ));
        assert!(!matches_run_command("", expected));
    }
}
