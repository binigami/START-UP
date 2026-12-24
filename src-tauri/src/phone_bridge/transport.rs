//! 3-Tier Automatic Transport Failover state machine:
//! Priority 1: Wi-Fi / Phone Hotspot LAN (TCP, 2.5s budget)
//! Priority 2: Bluetooth RFCOMM (Windows Winsock AF_BTH, 3.0s budget)
//! Priority 3: USB Cable (silent ADB forward to 127.0.0.1, 2.5s budget)

use super::{
    pairing::{PairedDevice, PairingConfig, STARTUP_SPP_UUID},
    protocol::{TransportKind, PROTOCOL_VERSION},
    session_crypto::{handshake_outbound_v2, SessionCipher},
};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

pub const DISCOVERY_PROBE: &[u8] = b"STARTUP_DISCOVER_V1";
pub const DISCONNECTED_MESSAGE: &str = "Phone disconnected — no way to reach phone";

pub const ACTIVE_READ_TIMEOUT: Duration = Duration::from_secs(2);
pub const ACTIVE_WRITE_TIMEOUT: Duration = Duration::from_secs(2);
pub const PING_INTERVAL: Duration = Duration::from_secs(3);
pub const LIVENESS_TIMEOUT: Duration = Duration::from_secs(7);

pub const WIFI_CONNECT_BUDGET: Duration = Duration::from_millis(2500);
pub const BT_CONNECT_BUDGET: Duration = Duration::from_millis(3000);
pub const USB_CONNECT_BUDGET: Duration = Duration::from_millis(2500);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TransportAttempts {
    pub wifi: String,
    pub bluetooth: String,
    pub usb: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransportReadiness {
    pub wifi_ready: bool,
    pub bt_ready: bool,
    pub usb_ready: bool,
    /// `"wifi"` | `"bluetooth"` | `"usb"` | `"none"`
    pub active: String,
}

impl Default for TransportReadiness {
    fn default() -> Self {
        Self {
            wifi_ready: false,
            bt_ready: false,
            usb_ready: false,
            active: "none".into(),
        }
    }
}

impl TransportKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TransportKind::Wifi => "wifi",
            TransportKind::Bluetooth => "bluetooth",
            TransportKind::Usb => "usb",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ConnectionState {
    Unpaired,
    Connecting {
        attempt: u32,
    },
    Connected {
        transport: TransportKind,
        phone_name: String,
        battery_pct: Option<u8>,
        charging: bool,
    },
    Disconnected {
        reason: String,
        tried: TransportAttempts,
    },
}

/// Calm exponential backoff schedule when paired and disconnected: 3s -> 8s -> 15s cap.
pub fn backoff_duration(attempt: u32) -> Duration {
    match attempt {
        0 => Duration::from_secs(3),
        1 => Duration::from_secs(8),
        _ => Duration::from_secs(15),
    }
}

pub trait BridgeStream: Read + Write + Send + 'static {
    fn usb_serial(&self) -> Option<&str> {
        None
    }
    fn set_io_timeouts(&self, _read: Duration, _write: Duration) {}
}

impl BridgeStream for TcpStream {
    fn set_io_timeouts(&self, read: Duration, write: Duration) {
        let _ = self.set_read_timeout(Some(read));
        let _ = self.set_write_timeout(Some(write));
    }
}

#[cfg(windows)]
impl BridgeStream for crate::platform::windows::bluetooth::RfcommStream {
    fn set_io_timeouts(&self, read: Duration, write: Duration) {
        self.set_timeouts(Some(read), Some(write));
    }
}

#[cfg(windows)]
pub struct UsbAdbStream {
    inner: TcpStream,
    serial: String,
    adb_port: u16,
}

#[cfg(windows)]
impl Read for UsbAdbStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

#[cfg(windows)]
impl Write for UsbAdbStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.inner.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(windows)]
impl BridgeStream for UsbAdbStream {
    fn usb_serial(&self) -> Option<&str> {
        Some(&self.serial)
    }
    fn set_io_timeouts(&self, read: Duration, write: Duration) {
        let _ = self.inner.set_read_timeout(Some(read));
        let _ = self.inner.set_write_timeout(Some(write));
    }
}

#[cfg(windows)]
impl Drop for UsbAdbStream {
    fn drop(&mut self) {
        crate::platform::windows::adb::remove_forward(&self.serial, self.adb_port);
    }
}

pub struct ConnectedStream {
    pub transport: TransportKind,
    pub stream: Box<dyn BridgeStream>,
    pub cipher: SessionCipher,
}

/// Pluggable transport connector so unit tests can exercise the 3-tier failover
/// deterministically without physical Wi-Fi, Bluetooth, or USB hardware.
pub trait TransportConnector {
    fn try_wifi(
        &self,
        cfg: &PairingConfig,
        paired: &PairedDevice,
    ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String>;
    fn try_bluetooth(
        &self,
        cfg: &PairingConfig,
        paired: &PairedDevice,
    ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String>;
    fn try_usb(
        &self,
        cfg: &PairingConfig,
        paired: &PairedDevice,
    ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String>;
}

/// Runs the strict Priority 1 (Wi-Fi) -> Priority 2 (Bluetooth) -> Priority 3 (USB) failover.
pub fn try_connect_failover(
    connector: &dyn TransportConnector,
    cfg: &PairingConfig,
    paired: &PairedDevice,
) -> Result<(ConnectedStream, TransportAttempts), TransportAttempts> {
    let mut tried = TransportAttempts::default();

    // Priority 1: Wi-Fi / Phone Hotspot LAN (2.5s budget)
    match connector.try_wifi(cfg, paired) {
        Ok((stream, cipher)) => {
            tried.wifi = "connected".into();
            return Ok((
                ConnectedStream {
                    transport: TransportKind::Wifi,
                    stream,
                    cipher,
                },
                tried,
            ));
        }
        Err(reason) => {
            tried.wifi = reason;
        }
    }

    // Priority 2: Bluetooth RFCOMM Backup (3.0s budget)
    match connector.try_bluetooth(cfg, paired) {
        Ok((stream, cipher)) => {
            tried.bluetooth = "connected".into();
            return Ok((
                ConnectedStream {
                    transport: TransportKind::Bluetooth,
                    stream,
                    cipher,
                },
                tried,
            ));
        }
        Err(reason) => {
            tried.bluetooth = reason;
        }
    }

    // Priority 3: USB Cable Backup (ADB, 2.5s budget)
    match connector.try_usb(cfg, paired) {
        Ok((stream, cipher)) => {
            tried.usb = "connected".into();
            return Ok((
                ConnectedStream {
                    transport: TransportKind::Usb,
                    stream,
                    cipher,
                },
                tried,
            ));
        }
        Err(reason) => {
            tried.usb = reason;
        }
    }

    Err(tried)
}

pub struct SystemConnector {
    pub pc_name: String,
    pub wifi_budget: Duration,
    pub bt_budget: Duration,
    pub usb_budget: Duration,
}

impl SystemConnector {
    pub fn new(pc_name: String) -> Self {
        Self {
            pc_name,
            wifi_budget: WIFI_CONNECT_BUDGET,
            bt_budget: BT_CONNECT_BUDGET,
            usb_budget: USB_CONNECT_BUDGET,
        }
    }
}

impl TransportConnector for SystemConnector {
    fn try_wifi(
        &self,
        cfg: &PairingConfig,
        paired: &PairedDevice,
    ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String> {
        let ip = paired
            .last_ip
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "No LAN/hotspot IP cached".to_string())?;
        let addr: SocketAddr = format!("{ip}:{}", cfg.port)
            .parse()
            .map_err(|_| "Invalid phone IP".to_string())?;
        let mut stream = TcpStream::connect_timeout(&addr, self.wifi_budget)
            .map_err(|_| "Wi-Fi / hotspot unreachable".to_string())?;
        let _ = stream.set_read_timeout(Some(ACTIVE_READ_TIMEOUT));
        let _ = stream.set_write_timeout(Some(ACTIVE_WRITE_TIMEOUT));
        let cipher = handshake_outbound_v2(&mut stream, &cfg.token, &cfg.device_id, &self.pc_name)?;
        Ok((Box::new(stream), cipher))
    }

    fn try_bluetooth(
        &self,
        cfg: &PairingConfig,
        paired: &PairedDevice,
    ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String> {
        #[cfg(windows)]
        {
            let resolved_mac = paired
                .phone_bt_mac
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    crate::platform::windows::bluetooth::find_bonded_mac_by_name(&paired.phone_name)
                })
                .ok_or_else(|| "No bonded Bluetooth phone MAC found".to_string())?;

            let mut stream = crate::platform::windows::bluetooth::connect_rfcomm(
                &resolved_mac,
                STARTUP_SPP_UUID,
                self.bt_budget,
            )?;
            stream.set_timeouts(Some(ACTIVE_READ_TIMEOUT), Some(ACTIVE_WRITE_TIMEOUT));
            let cipher =
                handshake_outbound_v2(&mut stream, &cfg.token, &cfg.device_id, &self.pc_name)?;
            Ok((Box::new(stream), cipher))
        }
        #[cfg(not(windows))]
        {
            let _ = (cfg, paired);
            Err("Bluetooth RFCOMM requires Windows".into())
        }
    }

    fn try_usb(
        &self,
        cfg: &PairingConfig,
        paired: &PairedDevice,
    ) -> Result<(Box<dyn BridgeStream>, SessionCipher), String> {
        #[cfg(windows)]
        {
            let (addr, serial) = crate::platform::windows::adb::probe_and_forward(
                cfg.adb_port,
                paired.usb_serial.as_deref(),
            )?;
            let inner = match TcpStream::connect_timeout(&addr, self.usb_budget) {
                Ok(s) => s,
                Err(_) => {
                    crate::platform::windows::adb::remove_forward(&serial, cfg.adb_port);
                    return Err("USB bridge port unreachable".to_string());
                }
            };
            let _ = inner.set_read_timeout(Some(ACTIVE_READ_TIMEOUT));
            let _ = inner.set_write_timeout(Some(ACTIVE_WRITE_TIMEOUT));
            let mut stream = UsbAdbStream {
                inner,
                serial,
                adb_port: cfg.adb_port,
            };
            let cipher =
                handshake_outbound_v2(&mut stream, &cfg.token, &cfg.device_id, &self.pc_name)?;
            Ok((Box::new(stream), cipher))
        }
        #[cfg(not(windows))]
        {
            let _ = (cfg, paired);
            Err("USB ADB bridge requires Windows".into())
        }
    }
}

/// Builds a v2 discovery reply payload for UDP LAN/hotspot beacons. Never includes the secret token.
pub fn discovery_reply_json(
    pc_name: &str,
    device_id: &str,
    port: u16,
    bt_mac: Option<&str>,
    pairing_active: bool,
) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "v": PROTOCOL_VERSION,
        "pc_name": pc_name,
        "device_id": device_id,
        "port": port,
        "bt_mac": bt_mac,
        "pairing_active": pairing_active,
    }))
    .unwrap_or_default()
}
