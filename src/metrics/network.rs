use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Instant;
use windows::Win32::Foundation::NO_ERROR;
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;

const IF_TYPE_SOFTWARE_LOOPBACK: u32 = 24;
const IF_TYPE_TUNNEL: u32 = 131;

#[derive(Debug, Clone)]
pub struct NetworkSample {
    pub up_bps: f64,
    pub down_bps: f64,
    pub link_tx_bps: u64,
    pub link_rx_bps: u64,
    pub total_sent_bytes: u64,
    pub total_recv_bytes: u64,
    pub adapters: Vec<String>,
}

pub struct NetworkCollector {
    prev_bytes: HashMap<u64, (u64, u64)>,
    last_sample: Option<Instant>,
    session_sent: u64,
    session_recv: u64,
}

fn decode_wide_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

pub fn is_virtual_or_filter_adapter(desc: &str) -> bool {
    let lower = desc.to_ascii_lowercase();
    const IGNORE_PATTERNS: &[&str] = &[
        "loopback",
        "wan miniport",
        "virtual",
        "hyper-v",
        "wsl",
        "vethernet",
        "filter",
        "qos",
        "wfp",
        "npcap",
        "teredo",
        "isatap",
        "6to4",
        "pseudo",
        "bluetooth",
        "tap-windows",
        "kernel debug",
    ];
    IGNORE_PATTERNS.iter().any(|p| lower.contains(p))
}

impl NetworkCollector {
    pub fn new() -> Self {
        let mut c = Self {
            prev_bytes: HashMap::with_capacity(8),
            last_sample: None,
            session_sent: 0,
            session_recv: 0,
        };
        let _ = c.sample(None);
        c
    }

    pub fn sample(&mut self, selected_adapter: Option<&str>) -> NetworkSample {
        let now = Instant::now();
        let dt = self
            .last_sample
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);
        self.last_sample = Some(now);

        // Guard against sleep/hibernate resume spikes
        let valid_dt = (0.05..=10.0).contains(&dt);

        let mut up_delta_total: u64 = 0;
        let mut down_delta_total: u64 = 0;
        let mut link_tx_total: u64 = 0;
        let mut link_rx_total: u64 = 0;
        let mut adapters = Vec::new();

        unsafe {
            let mut table_ptr: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            if GetIfTable2(&mut table_ptr) != NO_ERROR || table_ptr.is_null() {
                return NetworkSample {
                    up_bps: 0.0,
                    down_bps: 0.0,
                    link_tx_bps: 0,
                    link_rx_bps: 0,
                    total_sent_bytes: self.session_sent,
                    total_recv_bytes: self.session_recv,
                    adapters,
                };
            }

            let count = (*table_ptr).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table_ptr).Table.as_ptr(), count);

            for row in rows {
                if row.OperStatus != IfOperStatusUp {
                    continue;
                }
                if row.Type == IF_TYPE_SOFTWARE_LOOPBACK || row.Type == IF_TYPE_TUNNEL {
                    continue;
                }
                // Filter out non-hardware filter miniports when InterfaceAndOperStatusFlags indicates filter
                let desc = decode_wide_z(&row.Description);
                let alias = decode_wide_z(&row.Alias);
                if desc.is_empty() || is_virtual_or_filter_adapter(&desc) {
                    continue;
                }
                if is_virtual_or_filter_adapter(&alias) {
                    continue;
                }

                let label = if alias.is_empty() {
                    desc.clone()
                } else {
                    format!("{alias} ({desc})")
                };
                if !adapters.contains(&label) {
                    adapters.push(label.clone());
                }

                let luid = row.InterfaceLuid.Value;
                let in_octets = row.InOctets;
                let out_octets = row.OutOctets;

                let include = match selected_adapter {
                    None => true,
                    Some(target) => label == target || alias == target || desc == target,
                };

                if include {
                    if row.TransmitLinkSpeed > 0 && row.TransmitLinkSpeed < u64::MAX {
                        link_tx_total = link_tx_total.saturating_add(row.TransmitLinkSpeed);
                    }
                    if row.ReceiveLinkSpeed > 0 && row.ReceiveLinkSpeed < u64::MAX {
                        link_rx_total = link_rx_total.saturating_add(row.ReceiveLinkSpeed);
                    }
                }

                if let Some(&(prev_in, prev_out)) = self.prev_bytes.get(&luid)
                    && valid_dt
                    && include
                {
                    down_delta_total =
                        down_delta_total.saturating_add(in_octets.saturating_sub(prev_in));
                    up_delta_total =
                        up_delta_total.saturating_add(out_octets.saturating_sub(prev_out));
                }
                self.prev_bytes.insert(luid, (in_octets, out_octets));
            }

            FreeMibTable(table_ptr as *const c_void);
        }

        adapters.sort();

        if valid_dt {
            self.session_recv = self.session_recv.saturating_add(down_delta_total);
            self.session_sent = self.session_sent.saturating_add(up_delta_total);
        }

        let (up_bps, down_bps) = if valid_dt {
            (up_delta_total as f64 / dt, down_delta_total as f64 / dt)
        } else {
            (0.0, 0.0)
        };

        NetworkSample {
            up_bps,
            down_bps,
            link_tx_bps: link_tx_total,
            link_rx_bps: link_rx_total,
            total_sent_bytes: self.session_sent,
            total_recv_bytes: self.session_recv,
            adapters,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_virtual_adapters() {
        assert!(is_virtual_or_filter_adapter(
            "Software Loopback Interface 1"
        ));
        assert!(is_virtual_or_filter_adapter(
            "Hyper-V Virtual Ethernet Adapter"
        ));
        assert!(is_virtual_or_filter_adapter(
            "Intel(R) Ethernet Connection-WFP Native MAC Layer LightWeight Filter-0000"
        ));
        assert!(!is_virtual_or_filter_adapter(
            "Realtek PCIe 2.5GbE Family Controller"
        ));
        assert!(!is_virtual_or_filter_adapter(
            "Intel(R) Wi-Fi 6E AX211 160MHz"
        ));
    }
}
