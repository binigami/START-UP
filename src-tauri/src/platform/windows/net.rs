//! Windows local IPv4 LAN / phone-hotspot address enumeration and PC hostname lookup.
//! Filters out loopback, link-local, and common virtual adapters (WSL, Hyper-V, vEthernet,
//! Docker, VPN/TAP/TUN) and ranks physical Wi-Fi / Hotspot / Ethernet IPv4s strictly first.

use std::{
    collections::HashMap,
    net::{Ipv4Addr, UdpSocket},
    ptr::null_mut,
};
use windows_sys::Win32::NetworkManagement::{
    IpHelper::{
        FreeMibTable, GetIfTable2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211,
        IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_TABLE2,
    },
    Ndis::IfOperStatusUp,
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

#[derive(Debug, Clone)]
struct AdapterInfo {
    if_type: u32,
    oper_up: bool,
    hardware: bool,
    name_lower: String,
}

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn is_virtual_adapter_name(name_lower: &str) -> bool {
    const VIRTUAL_KEYWORDS: &[&str] = &[
        "vethernet",
        "hyper-v",
        "wsl",
        "docker",
        "virtualbox",
        "vmware",
        "vmnet",
        "vbox",
        "tailscale",
        "zerotier",
        "wireguard",
        "openvpn",
        "wintun",
        "tap-windows",
        "tap adapter",
        "tun ",
        "vpn",
        "loopback",
        "teredo",
        "isatap",
        "6to4",
        "bluetooth device (personal area network)",
        "npcap",
        "hamachi",
        "radmin",
    ];
    VIRTUAL_KEYWORDS.iter().any(|kw| name_lower.contains(kw))
}

fn is_hotspot_or_wifi_name(name_lower: &str) -> bool {
    name_lower.contains("wi-fi")
        || name_lower.contains("wifi")
        || name_lower.contains("wireless")
        || name_lower.contains("wlan")
        || name_lower.contains("hotspot")
        || name_lower.contains("local area connection*")
}

/// Scores and filters candidate `(ip, AdapterInfo)` pairs.
/// Lower rank value = higher priority:
/// - 0: Physical Wi-Fi / Wireless / Hotspot adapter
/// - 1: Physical Ethernet / USB tethering adapter
/// - 2: Other non-virtual physical adapter
fn filter_and_rank_ipv4s(candidates: &[(Ipv4Addr, Option<&AdapterInfo>)]) -> Vec<String> {
    let mut scored: Vec<(u8, String)> = Vec::new();
    for &(ip, info) in candidates {
        if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_multicast() {
            continue;
        }
        let rank = match info {
            Some(meta) => {
                if !meta.oper_up
                    || meta.if_type == IF_TYPE_SOFTWARE_LOOPBACK
                    || meta.if_type == IF_TYPE_TUNNEL
                    || is_virtual_adapter_name(&meta.name_lower)
                {
                    continue;
                }
                if meta.if_type == IF_TYPE_IEEE80211 || is_hotspot_or_wifi_name(&meta.name_lower) {
                    0
                } else if meta.if_type == IF_TYPE_ETHERNET_CSMACD && meta.hardware {
                    1
                } else if meta.hardware {
                    2
                } else {
                    continue;
                }
            }
            None => 2,
        };
        let s = ip.to_string();
        if let Some(existing) = scored.iter_mut().find(|(_, addr)| addr == &s) {
            if rank < existing.0 {
                existing.0 = rank;
            }
        } else {
            scored.push((rank, s));
        }
    }
    scored.sort_by_key(|(rank, _)| *rank);
    scored.into_iter().map(|(_, ip)| ip).collect()
}

fn read_adapter_map() -> HashMap<u32, AdapterInfo> {
    let mut map = HashMap::new();
    let mut table: *mut MIB_IF_TABLE2 = null_mut();
    if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
        return map;
    }
    struct TableGuard(*mut MIB_IF_TABLE2);
    impl Drop for TableGuard {
        fn drop(&mut self) {
            unsafe { FreeMibTable(self.0.cast()) };
        }
    }
    let owner = TableGuard(table);
    let rows = unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!((*owner.0).Table)
                .cast::<windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2>(),
            (*owner.0).NumEntries as usize,
        )
    };
    for r in rows {
        let alias = wide_to_string(&r.Alias);
        let desc = wide_to_string(&r.Description);
        let name_lower = format!("{} {}", alias, desc).to_ascii_lowercase();
        let hardware = (r.InterfaceAndOperStatusFlags._bitfield & 1) != 0;
        map.insert(
            r.InterfaceIndex,
            AdapterInfo {
                if_type: r.Type,
                oper_up: r.OperStatus == IfOperStatusUp,
                hardware,
                name_lower,
            },
        );
    }
    map
}

/// Returns active physical non-loopback, non-link-local IPv4 addresses on this PC
/// (filtering virtual adapters and ranking Wi-Fi / Hotspot first).
pub fn local_ipv4_addresses() -> Vec<String> {
    let adapters = read_adapter_map();
    let mut raw_rows: Vec<(Ipv4Addr, u32)> = Vec::new();
    let mut size: u32 = 0;

    unsafe {
        let rc = GetIpAddrTable(null_mut(), &mut size, 0);
        if (rc == ERROR_INSUFFICIENT_BUFFER || rc == NO_ERROR) && (4..=1024 * 1024).contains(&size)
        {
            let mut buf = vec![0u8; size as usize];
            if GetIpAddrTable(buf.as_mut_ptr(), &mut size, 0) == NO_ERROR && buf.len() >= 4 {
                let count = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
                let row_size = std::mem::size_of::<MibIpAddrRow>();
                let max_rows = (buf.len() - 4) / row_size;
                let rows_ptr = buf.as_ptr().add(4).cast::<MibIpAddrRow>();
                for i in 0..count.min(max_rows) {
                    let row = std::ptr::read_unaligned(rows_ptr.add(i));
                    let ip = Ipv4Addr::from(u32::from_be(row.dw_addr));
                    raw_rows.push((ip, row.dw_index));
                }
            }
        }
    }

    let candidates: Vec<(Ipv4Addr, Option<&AdapterInfo>)> = raw_rows
        .iter()
        .map(|&(ip, idx)| (ip, adapters.get(&idx)))
        .collect();
    let mut ips = filter_and_rank_ipv4s(&candidates);

    if ips.is_empty() {
        if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
            if sock.connect("192.0.2.1:80").is_ok() {
                if let Ok(addr) = sock.local_addr() {
                    if let std::net::IpAddr::V4(ip) = addr.ip() {
                        if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_virtual_nics_and_ranks_wifi_first() {
        let wsl = AdapterInfo {
            if_type: IF_TYPE_ETHERNET_CSMACD,
            oper_up: true,
            hardware: false,
            name_lower: "vethernet (wsl) hyper-v virtual ethernet adapter".into(),
        };
        let docker = AdapterInfo {
            if_type: IF_TYPE_ETHERNET_CSMACD,
            oper_up: true,
            hardware: true,
            name_lower: "vethernet (dockerdesktop)".into(),
        };
        let vpn = AdapterInfo {
            if_type: IF_TYPE_ETHERNET_CSMACD,
            oper_up: true,
            hardware: true,
            name_lower: "wireguard tunnel wintun".into(),
        };
        let eth = AdapterInfo {
            if_type: IF_TYPE_ETHERNET_CSMACD,
            oper_up: true,
            hardware: true,
            name_lower: "ethernet realtek pcie gbe family controller".into(),
        };
        let wifi = AdapterInfo {
            if_type: IF_TYPE_IEEE80211,
            oper_up: true,
            hardware: true,
            name_lower: "wi-fi intel(r) wi-fi 6 ax201".into(),
        };
        let candidates = vec![
            (Ipv4Addr::new(127, 0, 0, 1), Some(&eth)),
            (Ipv4Addr::new(169, 254, 10, 5), Some(&wifi)),
            (Ipv4Addr::new(172, 24, 0, 1), Some(&wsl)),
            (Ipv4Addr::new(172, 17, 0, 1), Some(&docker)),
            (Ipv4Addr::new(10, 8, 0, 2), Some(&vpn)),
            (Ipv4Addr::new(192, 168, 1, 20), Some(&eth)),
            (Ipv4Addr::new(192, 168, 43, 10), Some(&wifi)),
        ];
        let ranked = filter_and_rank_ipv4s(&candidates);
        assert_eq!(ranked, vec!["192.168.43.10", "192.168.1.20"]);
    }
}
