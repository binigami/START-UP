//! Windows-only per-user Startup Registry helper (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).
//! Never writes to the Registry unless the user explicitly toggles `start_with_windows` in Settings.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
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

/// Safely reads whether the `StartUpNotch` HKCU Run entry is currently present.
/// Never crashes or creates keys if the Registry key or value is absent.
pub(crate) fn is_enabled() -> bool {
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
    query == ERROR_SUCCESS && reg_type == REG_SZ && byte_len > 2
}

/// Writes or removes the `StartUpNotch` entry under `HKCU\...\Run`.
pub(crate) fn set_enabled(enabled: bool) -> Result<(), String> {
    let subkey = wide_null(RUN_SUBKEY);
    let value_name = wide_null(VALUE_NAME);
    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: valid NUL-terminated UTF-16 subkey pointer and stack out-pointer.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS || hkey.is_null() {
        return Err(format!(
            "Could not open Windows Startup registry key (error {status})."
        ));
    }
    let _guard = RegKeyGuard(hkey);

    if enabled {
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
    } else {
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
}
