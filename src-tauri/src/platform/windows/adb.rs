//! Silent Windows USB ADB transport helper for Phone Bridge.
//! Strictly applies `CREATE_NO_WINDOW` (`0x0800_0000`) so no console window ever flashes.

use std::{
    fs,
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const ADB_CMD_TIMEOUT: Duration = Duration::from_millis(1200);

/// Validates that a resolved `adb.exe` path is a local, absolute, non-reparse regular file.
pub fn validate_adb_path(path: &Path) -> Result<(), String> {
    crate::conversion::pickers::local_path(path)?;
    if !path
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("adb.exe"))
    {
        return Err("ADB binary must be named adb.exe".into());
    }
    let meta = fs::symlink_metadata(path).map_err(|_| "ADB binary not found".to_string())?;
    if !meta.is_file() || crate::platform::storage::linked(&meta) {
        return Err("ADB binary must be a regular local file".into());
    }
    Ok(())
}

/// Locates `adb.exe` on PATH or common Android SDK install directories, validating every candidate.
pub fn find_adb() -> Option<PathBuf> {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join("adb.exe");
            if validate_adb_path(&candidate).is_ok() {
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
    candidates
        .into_iter()
        .find(|p| validate_adb_path(p).is_ok())
}

fn run_adb_silent(adb: &Path, args: &[&str]) -> Result<String, String> {
    validate_adb_path(adb)?;
    let mut child = Command::new(adb)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("ADB launch failed: {e}"))?;

    let deadline = Instant::now() + ADB_CMD_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut stdout_buf = Vec::new();
                let mut stderr_buf = Vec::new();
                if let Some(mut out) = child.stdout.take() {
                    let _ = out.read_to_end(&mut stdout_buf);
                }
                if let Some(mut err) = child.stderr.take() {
                    let _ = err.read_to_end(&mut stderr_buf);
                }
                if !status.success() {
                    let err = String::from_utf8_lossy(&stderr_buf).trim().to_string();
                    return Err(if err.is_empty() {
                        "ADB command failed".into()
                    } else {
                        err
                    });
                }
                return Ok(String::from_utf8_lossy(&stdout_buf).into_owned());
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("ADB timed out".into());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("ADB wait failed: {e}"));
            }
        }
    }
}

/// Parses `adb devices` output and returns authorized physical USB device serials
/// (excluding emulators and wireless ADB endpoints).
pub fn parse_physical_serials(devices_output: &str) -> Vec<String> {
    devices_output
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            let state = parts.next()?;
            if state != "device" {
                return None;
            }
            // Exclude emulators and wireless TCP/mDNS ADB endpoints
            if serial.starts_with("emulator-")
                || serial.contains(':')
                || serial.contains("._adb-tls-")
            {
                return None;
            }
            Some(serial.to_string())
        })
        .collect()
}

/// Selects the explicit target USB serial from `adb devices` output.
pub fn select_physical_serial(
    devices_output: &str,
    preferred_serial: Option<&str>,
) -> Result<String, String> {
    let serials = parse_physical_serials(devices_output);
    if serials.is_empty() {
        return Err("No USB phone detected".into());
    }
    if let Some(pref) = preferred_serial.filter(|s| !s.trim().is_empty()) {
        if serials.iter().any(|s| s == pref) {
            return Ok(pref.to_string());
        }
    }
    if serials.len() == 1 {
        return Ok(serials[0].clone());
    }
    Err("Multiple USB devices attached — unable to determine paired phone".into())
}

/// Fast non-blocking check for whether an authorized physical USB Android device is attached via ADB.
pub fn is_usb_device_ready() -> bool {
    let Some(adb) = find_adb() else {
        return false;
    };
    run_adb_silent(&adb, &["devices"])
        .map(|out| has_authorized_device(&out))
        .unwrap_or(false)
}

/// Parses `adb devices` output and returns true if at least one authorized physical `device` is connected.
pub fn has_authorized_device(devices_output: &str) -> bool {
    !parse_physical_serials(devices_output).is_empty()
}

// The CLI accepts only numeric source ports, which can listen on every
// interface under adb -a. Use the local server protocol to specify localhost.
fn forward_request(serial: &str, port: u16, remove: bool) -> Result<String, String> {
    if serial.is_empty() || serial.len() > 256 || serial.contains([':', ';']) || port == 0 {
        return Err("Invalid USB forward".into());
    }
    let rule = if remove {
        format!("killforward:tcp:localhost:{port}")
    } else {
        format!("forward:norebind:tcp:localhost:{port};tcp:{port}")
    };
    let request = format!("host-serial:{serial}:{rule}");
    Ok(format!("{:04x}{request}", request.len()))
}
fn local_forward(serial: &str, port: u16, remove: bool) -> Result<(), String> {
    let request = forward_request(serial, port, remove)?;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 5037));
    let exchange = || -> std::io::Result<()> {
        let mut socket = TcpStream::connect_timeout(&addr, ADB_CMD_TIMEOUT)?;
        socket.set_read_timeout(Some(ADB_CMD_TIMEOUT))?;
        socket.set_write_timeout(Some(ADB_CMD_TIMEOUT))?;
        socket.write_all(request.as_bytes())?;
        // The server acknowledges the selected transport and then the rule.
        for _ in 0..2 {
            let mut status = [0; 4];
            socket.read_exact(&mut status)?;
            if &status != b"OKAY" {
                return Err(std::io::Error::other("ADB rejected loopback forward"));
            }
        }
        Ok(())
    };
    exchange().map_err(|e| e.to_string())
}

/// Select an authorized USB device and create an explicit loopback forward.
pub fn probe_and_forward(
    adb_port: u16,
    preferred_serial: Option<&str>,
) -> Result<(SocketAddr, String), String> {
    let adb = find_adb().ok_or_else(|| "ADB not installed".to_string())?;
    let devices = run_adb_silent(&adb, &["devices"])?;
    let serial = select_physical_serial(&devices, preferred_serial)?;
    local_forward(&serial, adb_port, false)?;
    Ok((
        SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, adb_port)),
        serial,
    ))
}

/// Best-effort cleanup of an owned `adb forward` rule on disconnect or shutdown.
pub fn remove_forward(serial: &str, adb_port: u16) {
    let _ = local_forward(serial, adb_port, true);
}

#[test]
fn explicit_loopback_rule() {
    let req = forward_request("abc123", 1234, false).unwrap();
    assert_eq!(usize::from_str_radix(&req[..4], 16).unwrap(), req.len() - 4);
    assert!(req.ends_with(":forward:norebind:tcp:localhost:1234;tcp:1234"));
    assert!(forward_request("abc123", 1234, true)
        .unwrap()
        .ends_with(":killforward:tcp:localhost:1234"));
}

#[cfg(test)]
mod tests {
    use super::{
        has_authorized_device, parse_physical_serials, select_physical_serial, validate_adb_path,
    };
    use std::path::Path;

    #[test]
    fn rejects_relative_unc_and_non_adb_paths() {
        assert!(validate_adb_path(Path::new("adb.exe")).is_err());
        assert!(validate_adb_path(Path::new(r"\\server\share\adb.exe")).is_err());
        let dir = tempfile::tempdir().unwrap();
        let fake_other = dir.path().join("not_adb.exe");
        std::fs::write(&fake_other, b"mz").unwrap();
        assert!(validate_adb_path(&fake_other).is_err());
        let valid = dir.path().join("adb.exe");
        std::fs::write(&valid, b"mz").unwrap();
        assert!(validate_adb_path(&valid).is_ok());
    }

    #[test]
    fn parses_adb_devices_output() {
        let ok = "List of devices attached\nR58N123456A\tdevice\n";
        assert!(has_authorized_device(ok));

        let unauth = "List of devices attached\nR58N123456A\tunauthorized\n";
        assert!(!has_authorized_device(unauth));

        let empty = "List of devices attached\n\n";
        assert!(!has_authorized_device(empty));
    }

    #[test]
    fn filters_emulators_wireless_and_selects_explicit_serial() {
        let mixed = "List of devices attached\n\
            emulator-5554\tdevice\n\
            192.168.1.44:5555\tdevice\n\
            R58N123456A\tdevice\n";
        assert_eq!(parse_physical_serials(mixed), vec!["R58N123456A"]);
        assert_eq!(select_physical_serial(mixed, None).unwrap(), "R58N123456A");

        let multi = "List of devices attached\n\
            R58N111111A\tdevice\n\
            R58N222222B\tdevice\n";
        assert!(select_physical_serial(multi, None).is_err());
        assert_eq!(
            select_physical_serial(multi, Some("R58N222222B")).unwrap(),
            "R58N222222B"
        );
    }
}
