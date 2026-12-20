//! Windows local IPv4 LAN / phone-hotspot address enumeration and PC hostname lookup.

use std::{
    net::{Ipv4Addr, UdpSocket},
    ptr::null_mut,
};

const ERROR_INSUFFICIENT_BUFFER: u32 = 122;
const NO_ERROR: u32 = 0;

#[repr(C)]
struct MibIpAddrRow {
    dw_addr: u32,
    dw_index: u32,
    dw_mask: u32,
    dw_bcast_addr: u32,
    dw_reasm_size: u32,
    unused1: u16,
    w_type: u16,
}

#[link(name = "iphlpapi")]
extern "system" {
    fn GetIpAddrTable(p_ip_addr_table: *mut u8, pdw_size: *mut u32, b_order: i32) -> u32;
}

/// Returns all active non-loopback, non-link-local IPv4 addresses on this PC
/// (covering both Wi-Fi LAN and phone USB/Wi-Fi hotspot adapters).
pub fn local_ipv4_addresses() -> Vec<String> {
    let mut ips = Vec::new();
    let mut size: u32 = 0;

    unsafe {
        let rc = GetIpAddrTable(null_mut(), &mut size, 0);
        if (rc == ERROR_INSUFFICIENT_BUFFER || rc == NO_ERROR) && (4..=1024 * 1024).contains(&size) {
            let mut buf = vec![0u8; size as usize];
            if GetIpAddrTable(buf.as_mut_ptr(), &mut size, 0) == NO_ERROR && buf.len() >= 4 {
                let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
                let row_size = std::mem::size_of::<MibIpAddrRow>();
                let max_rows = (buf.len() - 4) / row_size;
                let rows_ptr = buf.as_ptr().add(4).cast::<MibIpAddrRow>();
                for i in 0..count.min(max_rows) {
                    let row = std::ptr::read_unaligned(rows_ptr.add(i));
                    // dw_addr is in network byte order (in_addr)
                    let ip = Ipv4Addr::from(u32::from_be(row.dw_addr));
                    if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() {
                        let s = ip.to_string();
                        if !ips.contains(&s) {
                            ips.push(s);
                        }
                    }
                }
            }
        }
    }

    if ips.is_empty() {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect("192.0.2.1:80").is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let std::net::IpAddr::V4(ip) = addr.ip() {
                        if !ip.is_loopback() && !ip.is_unspecified() {
                            ips.push(ip.to_string());
                        }
                    }
                }
            }
        }
    }

    ips
}

pub fn pc_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Windows PC".into())
}
