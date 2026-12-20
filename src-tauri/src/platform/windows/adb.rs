//! Silent Windows USB ADB transport helper for Phone Bridge.
//! Strictly applies `CREATE_NO_WINDOW` (`0x0800_0000`) so no console window ever flashes.

use std::{
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Locates `adb.exe` on PATH or common Android SDK install directories.
pub fn find_adb() -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join("adb.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    let mut candidates = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join(r"Android\Sdk\platform-tools\adb.exe"));
    }
    for env_key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(root) = std::env::var_os(env_key) {
            candidates.push(PathBuf::from(root).join(r"platform-tools\adb.exe"));
        }
    }
    candidates.push(PathBuf::from(r"C:\Android\platform-tools\adb.exe"));
    candidates.into_iter().find(|p| p.is_file())
}

fn run_adb_silent(adb: &PathBuf, args: &[&str]) -> Result<String, String> {
    let out = Command::new(adb)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("ADB launch failed: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "ADB command failed".into()
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Parses `adb devices` output and returns true if at least one authorized `device` is connected.
pub fn has_authorized_device(devices_output: &str) -> bool {
    devices_output
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .any(|line| {
            let mut parts = line.split_whitespace();
            let _serial = parts.next();
            matches!(parts.next(), Some("device"))
        })
}

/// Checks for an attached USB Android device, sets up `adb forward tcp:<port> tcp:<port>`,
/// and returns `127.0.0.1:<port>` ready for TCP connection.
pub fn probe_and_forward(adb_port: u16) -> Result<SocketAddr, String> {
    let adb = find_adb().ok_or_else(|| "ADB not installed".to_string())?;
    let devices = run_adb_silent(&adb, &["devices"])?;
    if !has_authorized_device(&devices) {
        return Err("No USB phone detected".into());
    }
    let spec = format!("tcp:{adb_port}");
    run_adb_silent(&adb, &["forward", &spec, &spec])?;
    Ok(SocketAddr::V4(SocketAddrV4::new(
        Ipv4Addr::LOCALHOST,
        adb_port,
    )))
}

#[cfg(test)]
mod tests {
    use super::has_authorized_device;

    #[test]
    fn parses_adb_devices_output() {
        let ok = "List of devices attached\nR58N123456A\tdevice\n";
        assert!(has_authorized_device(ok));

        let unauth = "List of devices attached\nR58N123456A\tunauthorized\n";
        assert!(!has_authorized_device(unauth));

        let empty = "List of devices attached\n\n";
        assert!(!has_authorized_device(empty));
    }
}
