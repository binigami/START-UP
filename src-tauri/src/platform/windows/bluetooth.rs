//! Native Windows Bluetooth RFCOMM (`AF_BTH` / `BTHPROTO_RFCOMM`) transport,
//! local RFCOMM SDP server listener, bonded device enumeration, and local radio MAC discovery.
//! All Win32/Winsock Bluetooth calls are isolated here.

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
const SO_ERROR: i32 = 0x1007;
const INVALID_SOCKET: usize = !0usize;
const BT_PORT_ANY: u32 = u32::MAX;
const FIONBIO: i32 = 0x8004_667eu32 as i32;
const WSAEWOULDBLOCK: i32 = 10035;
const NS_BTH: u32 = 16;
const RNRSERVICE_REGISTER: i32 = 0;
const RNRSERVICE_DELETE: i32 = 2;

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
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

#[repr(C)]
struct FdSet {
    fd_count: u32,
    fd_array: [usize; 64],
}

#[repr(C)]
struct TimeVal {
    tv_sec: i32,
    tv_usec: i32,
}

#[repr(C)]
struct SocketAddress {
    lp_sockaddr: *mut u8,
    i_sockaddr_length: i32,
}

#[repr(C)]
struct CsAddrInfo {
    local_addr: SocketAddress,
    remote_addr: SocketAddress,
    i_socket_type: i32,
    i_protocol: i32,
}

#[repr(C)]
struct WsaQuerySetW {
    dw_size: u32,
    lpsz_service_instance_name: *mut u16,
    lp_service_class_id: *mut Guid,
    lp_version: *mut c_void,
    lpsz_comment: *mut u16,
    dw_name_space: u32,
    lp_ns_provider_id: *mut Guid,
    lpsz_context: *mut u16,
    dw_number_of_protocols: u32,
    lpafp_protocols: *mut c_void,
    lpsz_query_string: *mut u16,
    dw_number_of_cs_addrs: u32,
    lpcsa_buffer: *mut CsAddrInfo,
    dw_output_flags: u32,
    lp_blob: *mut c_void,
}

#[link(name = "ws2_32")]
extern "system" {
    fn WSAStartup(version: u16, data: *mut WsaData) -> i32;
    fn socket(af: i32, ty: i32, protocol: i32) -> usize;
    fn bind(s: usize, name: *const u8, namelen: i32) -> i32;
    fn listen(s: usize, backlog: i32) -> i32;
    fn accept(s: usize, addr: *mut u8, addrlen: *mut i32) -> usize;
    fn getsockname(s: usize, name: *mut u8, namelen: *mut i32) -> i32;
    fn connect(s: usize, name: *const u8, namelen: i32) -> i32;
    fn send(s: usize, buf: *const u8, len: i32, flags: i32) -> i32;
    fn recv(s: usize, buf: *mut u8, len: i32, flags: i32) -> i32;
    fn setsockopt(s: usize, level: i32, optname: i32, optval: *const u8, optlen: i32) -> i32;
    fn getsockopt(s: usize, level: i32, optname: i32, optval: *mut u8, optlen: *mut i32) -> i32;
    fn ioctlsocket(s: usize, cmd: i32, argp: *mut u32) -> i32;
    fn select(
        nfds: i32,
        readfds: *mut FdSet,
        writefds: *mut FdSet,
        exceptfds: *mut FdSet,
        timeout: *const TimeVal,
    ) -> i32;
    fn WSASetServiceW(qs: *const WsaQuerySetW, ess_operation: i32, dw_control_flags: u32) -> i32;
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

/// Returns true if a local Windows Bluetooth radio is present and active.
pub fn bluetooth_radio_ready() -> bool {
    local_bluetooth_mac().is_some()
}

/// A Windows-bonded Bluetooth device discovered from the local OS pairing store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BondedBtDevice {
    pub name: String,
    pub mac: String,
    pub authenticated: bool,
    pub connected: bool,
}

/// Enumerates already-bonded Windows Bluetooth devices without issuing a slow radio inquiry.
pub fn enumerate_bonded_devices() -> Vec<BondedBtDevice> {
    #[repr(C)]
    struct BluetoothDeviceSearchParams {
        dw_size: u32,
        f_return_authenticated: i32,
        f_return_remembered: i32,
        f_return_unknown: i32,
        f_return_connected: i32,
        f_issue_inquiry: i32,
        c_timeout_multiplier: u8,
        h_radio: *mut c_void,
    }
    #[repr(C)]
    struct BluetoothDeviceInfo {
        dw_size: u32,
        address: u64,
        ul_class_of_device: u32,
        f_connected: i32,
        f_remembered: i32,
        f_authenticated: i32,
        st_last_seen: [u16; 8],
        st_last_used: [u16; 8],
        sz_name: [u16; 248],
    }
    type FindFirstDevFn = unsafe extern "system" fn(
        *const BluetoothDeviceSearchParams,
        *mut BluetoothDeviceInfo,
    ) -> *mut c_void;
    type FindNextDevFn = unsafe extern "system" fn(*mut c_void, *mut BluetoothDeviceInfo) -> i32;
    type FindCloseDevFn = unsafe extern "system" fn(*mut c_void) -> i32;

    let dll_name: Vec<u16> = "BluetoothAPIs.dll\0".encode_utf16().collect();
    let mut results = Vec::new();
    unsafe {
        let module = LoadLibraryW(dll_name.as_ptr());
        if module.is_null() {
            return results;
        }
        let p_first = GetProcAddress(module, c"BluetoothFindFirstDevice".as_ptr().cast());
        let p_next = GetProcAddress(module, c"BluetoothFindNextDevice".as_ptr().cast());
        let p_close = GetProcAddress(module, c"BluetoothFindDeviceClose".as_ptr().cast());
        if !p_first.is_null() && !p_next.is_null() && !p_close.is_null() {
            let find_first: FindFirstDevFn = std::mem::transmute(p_first);
            let find_next: FindNextDevFn = std::mem::transmute(p_next);
            let find_close: FindCloseDevFn = std::mem::transmute(p_close);

            let params = BluetoothDeviceSearchParams {
                dw_size: std::mem::size_of::<BluetoothDeviceSearchParams>() as u32,
                f_return_authenticated: 1,
                f_return_remembered: 1,
                f_return_unknown: 0,
                f_return_connected: 1,
                f_issue_inquiry: 0,
                c_timeout_multiplier: 0,
                h_radio: null_mut(),
            };
            let mut info: BluetoothDeviceInfo = std::mem::zeroed();
            info.dw_size = std::mem::size_of::<BluetoothDeviceInfo>() as u32;
            let search = find_first(&params, &mut info);
            if !search.is_null() {
                loop {
                    if info.address != 0 {
                        let end = info
                            .sz_name
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(info.sz_name.len());
                        let name = String::from_utf16_lossy(&info.sz_name[..end])
                            .trim()
                            .to_string();
                        results.push(BondedBtDevice {
                            name,
                            mac: format_bt_mac(info.address),
                            authenticated: info.f_authenticated != 0,
                            connected: info.f_connected != 0,
                        });
                    }
                    info = std::mem::zeroed();
                    info.dw_size = std::mem::size_of::<BluetoothDeviceInfo>() as u32;
                    if find_next(search, &mut info) == 0 {
                        break;
                    }
                }
                find_close(search);
            }
        }
        FreeLibrary(module);
    }
    results
}

/// Resolves a paired phone's Bluetooth MAC from Windows' bonded device store by name
/// when Android did not expose its own hardware MAC during QR/OTP pairing.
pub fn find_bonded_mac_by_name(phone_name: &str) -> Option<String> {
    let needle = phone_name.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    let devices = enumerate_bonded_devices();
    if let Some(exact) = devices
        .iter()
        .find(|d| d.name.to_ascii_lowercase() == needle)
    {
        return Some(exact.mac.clone());
    }
    devices
        .into_iter()
        .find(|d| {
            let dn = d.name.to_ascii_lowercase();
            !dn.is_empty() && (dn.contains(&needle) || needle.contains(&dn))
        })
        .map(|d| d.mac)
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

/// Local Windows Bluetooth RFCOMM server listener with SDP service registration.
/// Allows paired Android phones to connect straight to the PC's real `bt_mac`
/// using the Start Up SPP UUID even when Android hides its own MAC address.
pub struct RfcommListener {
    sock: usize,
    local_addr: SockAddrBth,
    service_guid: Guid,
    sdp_registered: bool,
    service_name: Vec<u16>,
    comment: Vec<u16>,
}

impl RfcommListener {
    pub fn bind_and_register(service_uuid: &str) -> Result<Self, String> {
        ensure_wsa();
        let service_guid = parse_guid(service_uuid)?;
        let sock = unsafe { socket(AF_BTH, SOCK_STREAM, BTHPROTO_RFCOMM) };
        if sock == INVALID_SOCKET {
            let code = unsafe { WSAGetLastError() };
            return Err(format!("Bluetooth RFCOMM socket unavailable (WSA {code})"));
        }

        let mut bind_addr = SockAddrBth {
            address_family: AF_BTH as u16,
            bt_addr: 0,
            service_class_id: Guid {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            },
            port: BT_PORT_ANY,
        };
        let addr_len = std::mem::size_of::<SockAddrBth>() as i32;
        if unsafe { bind(sock, (&bind_addr as *const SockAddrBth).cast(), addr_len) } != 0 {
            let code = unsafe { WSAGetLastError() };
            unsafe {
                let _ = closesocket(sock);
            }
            return Err(format!("Bluetooth RFCOMM bind failed (WSA {code})"));
        }

        let mut got_len = addr_len;
        if unsafe { getsockname(sock, (&mut bind_addr as *mut SockAddrBth).cast(), &mut got_len) }
            != 0
        {
            let code = unsafe { WSAGetLastError() };
            unsafe {
                let _ = closesocket(sock);
            }
            return Err(format!("Bluetooth getsockname failed (WSA {code})"));
        }

        if unsafe { listen(sock, 4) } != 0 {
            let code = unsafe { WSAGetLastError() };
            unsafe {
                let _ = closesocket(sock);
            }
            return Err(format!("Bluetooth RFCOMM listen failed (WSA {code})"));
        }

        let mut nonblocking: u32 = 1;
        unsafe {
            let _ = ioctlsocket(sock, FIONBIO, &mut nonblocking);
        }

        let mut listener = Self {
            sock,
            local_addr: bind_addr,
            service_guid,
            sdp_registered: false,
            service_name: "Start Up Phone Bridge\0".encode_utf16().collect(),
            comment: "Start Up Notch zero-cloud RFCOMM bridge\0"
                .encode_utf16()
                .collect(),
        };
        listener.sdp_registered = listener.set_sdp(RNRSERVICE_REGISTER);
        Ok(listener)
    }

    fn set_sdp(&mut self, operation: i32) -> bool {
        let mut local_copy = self.local_addr;
        let mut guid_copy = self.service_guid;
        let mut cs_addr = CsAddrInfo {
            local_addr: SocketAddress {
                lp_sockaddr: (&mut local_copy as *mut SockAddrBth).cast(),
                i_sockaddr_length: std::mem::size_of::<SockAddrBth>() as i32,
            },
            remote_addr: SocketAddress {
                lp_sockaddr: null_mut(),
                i_sockaddr_length: 0,
            },
            i_socket_type: SOCK_STREAM,
            i_protocol: BTHPROTO_RFCOMM,
        };
        let qs = WsaQuerySetW {
            dw_size: std::mem::size_of::<WsaQuerySetW>() as u32,
            lpsz_service_instance_name: self.service_name.as_mut_ptr(),
            lp_service_class_id: &mut guid_copy,
            lp_version: null_mut(),
            lpsz_comment: self.comment.as_mut_ptr(),
            dw_name_space: NS_BTH,
            lp_ns_provider_id: null_mut(),
            lpsz_context: null_mut(),
            dw_number_of_protocols: 0,
            lpafp_protocols: null_mut(),
            lpsz_query_string: null_mut(),
            dw_number_of_cs_addrs: 1,
            lpcsa_buffer: &mut cs_addr,
            dw_output_flags: 0,
            lp_blob: null_mut(),
        };
        unsafe { WSASetServiceW(&qs, operation, 0) == 0 }
    }

    /// Non-blocking accept: returns `Some((RfcommStream, Option<peer_bt_mac>))` when a phone connects.
    pub fn accept_nonblocking(&self) -> Option<(RfcommStream, Option<String>)> {
        let mut peer: SockAddrBth = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of::<SockAddrBth>() as i32;
        let client = unsafe { accept(self.sock, (&mut peer as *mut SockAddrBth).cast(), &mut len) };
        if client == INVALID_SOCKET {
            return None;
        }
        // Put accepted client socket back into blocking mode with explicit read/write timeouts.
        let mut blocking: u32 = 0;
        unsafe {
            let _ = ioctlsocket(client, FIONBIO, &mut blocking);
        }
        let stream = RfcommStream { sock: client };
        stream.set_timeouts(Some(Duration::from_secs(2)), Some(Duration::from_secs(2)));
        let peer_bt_addr = peer.bt_addr;
        let peer_mac = if peer_bt_addr != 0 {
            Some(format_bt_mac(peer_bt_addr))
        } else {
            None
        };
        Some((stream, peer_mac))
    }
}

impl Drop for RfcommListener {
    fn drop(&mut self) {
        if self.sdp_registered {
            let _ = self.set_sdp(RNRSERVICE_DELETE);
        }
        if self.sock != INVALID_SOCKET {
            unsafe {
                let _ = closesocket(self.sock);
            }
        }
    }
}

/// Connects to a paired phone's Bluetooth RFCOMM SPP service by MAC + UUID,
/// strictly bounded by `timeout` via non-blocking connect + `select()`.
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

    let addr = SockAddrBth {
        address_family: AF_BTH as u16,
        bt_addr,
        service_class_id,
        port: 0, // Resolve RFCOMM channel via SDP from service_class_id
    };

    // Switch to non-blocking so connect() strictly honors `timeout` instead of hanging 20+ seconds.
    let mut nonblocking: u32 = 1;
    unsafe {
        let _ = ioctlsocket(stream.sock, FIONBIO, &mut nonblocking);
    }

    let rc = unsafe {
        connect(
            stream.sock,
            (&addr as *const SockAddrBth).cast(),
            std::mem::size_of::<SockAddrBth>() as i32,
        )
    };
    if rc != 0 {
        let code = unsafe { WSAGetLastError() };
        if code != WSAEWOULDBLOCK {
            return Err(format!("Bluetooth RFCOMM unreachable (WSA {code})"));
        }
        let mut write_set = FdSet {
            fd_count: 1,
            fd_array: [0; 64],
        };
        write_set.fd_array[0] = stream.sock;
        let mut err_set = FdSet {
            fd_count: 1,
            fd_array: [0; 64],
        };
        err_set.fd_array[0] = stream.sock;
        let tv = TimeVal {
            tv_sec: timeout.as_secs().min(i32::MAX as u64) as i32,
            tv_usec: timeout.subsec_micros() as i32,
        };
        let sel = unsafe { select(0, null_mut(), &mut write_set, &mut err_set, &tv) };
        if sel <= 0 {
            return Err("Bluetooth RFCOMM timed out".into());
        }
        let mut so_err: i32 = 0;
        let mut so_len = std::mem::size_of::<i32>() as i32;
        unsafe {
            let _ = getsockopt(
                stream.sock,
                SOL_SOCKET,
                SO_ERROR,
                (&mut so_err as *mut i32).cast(),
                &mut so_len,
            );
        }
        if err_set.fd_count > 0 || so_err != 0 {
            return Err(format!("Bluetooth RFCOMM unreachable (WSA {so_err})"));
        }
    }

    // Restore blocking mode with explicit 2s read/write timeouts.
    let mut blocking: u32 = 0;
    unsafe {
        let _ = ioctlsocket(stream.sock, FIONBIO, &mut blocking);
    }
    stream.set_timeouts(Some(Duration::from_secs(2)), Some(Duration::from_secs(2)));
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
