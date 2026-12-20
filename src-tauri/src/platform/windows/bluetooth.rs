//! Native Windows Bluetooth RFCOMM (`AF_BTH` / `BTHPROTO_RFCOMM`) transport and
//! local radio MAC discovery. All Win32/Winsock Bluetooth calls are isolated here.

use std::{
    ffi::c_void,
    io::{self, Read, Write},
    ptr::null_mut,
    sync::Once,
    time::Duration,
};

const AF_BTH: i32 = 32;
const SOCK_STREAM: i32 = 1;
const BTHPROTO_RFCOMM: i32 = 3;
const SOL_SOCKET: i32 = 0xffff;
const SO_RCVTIMEO: i32 = 0x1006;
const SO_SNDTIMEO: i32 = 0x1005;
const INVALID_SOCKET: usize = !0usize;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C, packed)]
struct SockAddrBth {
    address_family: u16,
    bt_addr: u64,
    service_class_id: Guid,
    port: u32,
}

#[repr(C)]
struct WsaData {
    version: u16,
    high_version: u16,
    max_sockets: u16,
    max_udp_dg: u16,
    vendor_info: *mut u8,
    description: [u8; 257],
    system_status: [u8; 129],
}

#[link(name = "ws2_32")]
extern "system" {
    fn WSAStartup(version: u16, data: *mut WsaData) -> i32;
    fn socket(af: i32, ty: i32, protocol: i32) -> usize;
    fn connect(s: usize, name: *const u8, namelen: i32) -> i32;
    fn send(s: usize, buf: *const u8, len: i32, flags: i32) -> i32;
    fn recv(s: usize, buf: *mut u8, len: i32, flags: i32) -> i32;
    fn setsockopt(s: usize, level: i32, optname: i32, optval: *const u8, optlen: i32) -> i32;
    fn closesocket(s: usize) -> i32;
    fn WSAGetLastError() -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, proc_name: *const u8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

static WSA_INIT: Once = Once::new();

fn ensure_wsa() {
    WSA_INIT.call_once(|| unsafe {
        let mut data: WsaData = std::mem::zeroed();
        let _ = WSAStartup(0x0202, &mut data);
    });
}

/// Parses a colon- or dash-separated 6-byte Bluetooth MAC (`AA:BB:CC:DD:EE:FF`) into `BTH_ADDR`.
pub fn parse_bt_mac(mac: &str) -> Result<u64, String> {
    let hex: String = mac
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if hex.len() != 12 {
        return Err("Invalid Bluetooth MAC address".into());
    }
    u64::from_str_radix(&hex, 16).map_err(|_| "Invalid Bluetooth MAC address".into())
}

/// Formats a `BTH_ADDR` into uppercase `AA:BB:CC:DD:EE:FF`.
pub fn format_bt_mac(addr: u64) -> String {
    let bytes = addr.to_be_bytes();
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7]
    )
}

fn parse_guid(uuid: &str) -> Result<Guid, String> {
    let hex: String = uuid.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return Err("Invalid Bluetooth service UUID".into());
    }
    let data1 = u32::from_str_radix(&hex[0..8], 16).map_err(|_| "Invalid UUID")?;
    let data2 = u16::from_str_radix(&hex[8..12], 16).map_err(|_| "Invalid UUID")?;
    let data3 = u16::from_str_radix(&hex[12..16], 16).map_err(|_| "Invalid UUID")?;
    let mut data4 = [0u8; 8];
    for (i, slot) in data4.iter_mut().enumerate() {
        let start = 16 + i * 2;
        *slot = u8::from_str_radix(&hex[start..start + 2], 16).map_err(|_| "Invalid UUID")?;
    }
    Ok(Guid {
        data1,
        data2,
        data3,
        data4,
    })
}

/// Queries the first local Windows Bluetooth radio MAC address via `BluetoothAPIs.dll`.
/// Returns `None` cleanly if Bluetooth hardware or drivers are unavailable.
pub fn local_bluetooth_mac() -> Option<String> {
    #[repr(C)]
    struct BluetoothFindRadioParams {
        dw_size: u32,
    }
    #[repr(C)]
    struct BluetoothRadioInfo {
        dw_size: u32,
        address: u64,
        sz_name: [u16; 248],
        ul_class_of_device: u32,
        lmp_subversion: u16,
        manufacturer: u16,
    }
    type FindFirstFn =
        unsafe extern "system" fn(*const BluetoothFindRadioParams, *mut *mut c_void) -> *mut c_void;
    type GetInfoFn = unsafe extern "system" fn(*mut c_void, *mut BluetoothRadioInfo) -> u32;
    type FindCloseFn = unsafe extern "system" fn(*mut c_void) -> i32;

    let dll_name: Vec<u16> = "BluetoothAPIs.dll\0".encode_utf16().collect();
    unsafe {
        let module = LoadLibraryW(dll_name.as_ptr());
        if module.is_null() {
            return None;
        }
        let find_first_ptr = GetProcAddress(module, c"BluetoothFindFirstRadio".as_ptr().cast());
        let get_info_ptr = GetProcAddress(module, c"BluetoothGetRadioInfo".as_ptr().cast());
        let find_close_ptr = GetProcAddress(module, c"BluetoothFindRadioClose".as_ptr().cast());
        let mut mac = None;
        if !find_first_ptr.is_null() && !get_info_ptr.is_null() && !find_close_ptr.is_null() {
            let find_first: FindFirstFn = std::mem::transmute(find_first_ptr);
            let get_info: GetInfoFn = std::mem::transmute(get_info_ptr);
            let find_close: FindCloseFn = std::mem::transmute(find_close_ptr);

            let params = BluetoothFindRadioParams {
                dw_size: std::mem::size_of::<BluetoothFindRadioParams>() as u32,
            };
            let mut radio: *mut c_void = null_mut();
            let search = find_first(&params, &mut radio);
            if !search.is_null() && !radio.is_null() {
                let mut info: BluetoothRadioInfo = std::mem::zeroed();
                info.dw_size = std::mem::size_of::<BluetoothRadioInfo>() as u32;
                if get_info(radio, &mut info) == 0 && info.address != 0 {
                    mac = Some(format_bt_mac(info.address));
                }
                CloseHandle(radio);
                find_close(search);
            }
        }
        FreeLibrary(module);
        mac
    }
}

/// Native Windows Winsock RFCOMM stream (`AF_BTH` / `BTHPROTO_RFCOMM`).
pub struct RfcommStream {
    sock: usize,
}

impl RfcommStream {
    pub fn set_timeouts(&self, read: Option<Duration>, write: Option<Duration>) {
        unsafe {
            if let Some(d) = read {
                let ms = d.as_millis().min(u32::MAX as u128) as u32;
                let _ = setsockopt(
                    self.sock,
                    SOL_SOCKET,
                    SO_RCVTIMEO,
                    (&ms as *const u32).cast(),
                    std::mem::size_of::<u32>() as i32,
                );
            }
            if let Some(d) = write {
                let ms = d.as_millis().min(u32::MAX as u128) as u32;
                let _ = setsockopt(
                    self.sock,
                    SOL_SOCKET,
                    SO_SNDTIMEO,
                    (&ms as *const u32).cast(),
                    std::mem::size_of::<u32>() as i32,
                );
            }
        }
    }
}

impl Drop for RfcommStream {
    fn drop(&mut self) {
        if self.sock != INVALID_SOCKET {
            unsafe {
                let _ = closesocket(self.sock);
            }
        }
    }
}

impl Read for RfcommStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let max_len = buf.len().min(i32::MAX as usize) as i32;
        let n = unsafe { recv(self.sock, buf.as_mut_ptr(), max_len, 0) };
        if n < 0 {
            let code = unsafe { WSAGetLastError() };
            Err(io::Error::from_raw_os_error(code))
        } else {
            Ok(n as usize)
        }
    }
}

impl Write for RfcommStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let max_len = buf.len().min(i32::MAX as usize) as i32;
        let n = unsafe { send(self.sock, buf.as_ptr(), max_len, 0) };
        if n < 0 {
            let code = unsafe { WSAGetLastError() };
            Err(io::Error::from_raw_os_error(code))
        } else {
            Ok(n as usize)
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Connects to a paired phone's Bluetooth RFCOMM SPP service by MAC + UUID.
pub fn connect_rfcomm(mac: &str, service_uuid: &str, timeout: Duration) -> Result<RfcommStream, String> {
    ensure_wsa();
    let bt_addr = parse_bt_mac(mac)?;
    let service_class_id = parse_guid(service_uuid)?;
    let sock = unsafe { socket(AF_BTH, SOCK_STREAM, BTHPROTO_RFCOMM) };
    if sock == INVALID_SOCKET {
        let code = unsafe { WSAGetLastError() };
        return Err(format!("Bluetooth radio unavailable (WSA {code})"));
    }
    let stream = RfcommStream { sock };
    stream.set_timeouts(Some(timeout), Some(timeout));

    let addr = SockAddrBth {
        address_family: AF_BTH as u16,
        bt_addr,
        service_class_id,
        port: 0, // Resolve RFCOMM channel via SDP from service_class_id
    };
    let rc = unsafe {
        connect(
            stream.sock,
            (&addr as *const SockAddrBth).cast(),
            std::mem::size_of::<SockAddrBth>() as i32,
        )
    };
    if rc != 0 {
        let code = unsafe { WSAGetLastError() };
        return Err(format!("Bluetooth RFCOMM unreachable (WSA {code})"));
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bt_mac_roundtrip() {
        let parsed = parse_bt_mac("aa:bb:cc:11:22:33").unwrap();
        assert_eq!(format_bt_mac(parsed), "AA:BB:CC:11:22:33");
        assert!(parse_bt_mac("not-a-mac").is_err());
    }

    #[test]
    fn guid_parses_spp_uuid() {
        let g = parse_guid("8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f").unwrap();
        assert_eq!(g.data1, 0x8f4e2a10);
        assert_eq!(g.data2, 0x6c3b);
        assert_eq!(g.data3, 0x4d91);
        assert_eq!(g.data4[0], 0x9b);
        assert_eq!(g.data4[7], 0x6f);
    }
}
