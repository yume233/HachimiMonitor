use crate::config::{MetricItemConfig, MetricKind, NetworkUnit};
use std::collections::VecDeque;

pub const HISTORY_CAPACITY: usize = 60;

#[derive(Debug, Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub mem_mb: f32,
}

#[derive(Debug, Clone, Default)]
pub struct MetricsSnapshot {
    pub cpu_usage_pct: f32,
    pub cpu_freq_ghz: Option<f32>,
    pub cpu_temp_c: Option<f32>,
    pub cpu_temp_source: String,
    pub cpu_power_w: Option<f32>,

    pub ram_usage_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,

    pub gpu_name: String,
    pub gpu_usage_pct: Option<f32>,
    pub gpu_mem_used_mb: Option<f32>,
    pub gpu_mem_total_mb: Option<f32>,
    pub gpu_mem_pct: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    pub gpu_power_w: Option<f32>,
    pub gpu_fan_pct: Option<u32>,

    pub net_up_bps: f64,
    pub net_down_bps: f64,
    pub net_link_tx_bps: u64,
    pub net_link_rx_bps: u64,
    pub net_total_sent_bytes: u64,
    pub net_total_recv_bytes: u64,
    pub available_adapters: Vec<String>,

    pub disk_read_bps: f64,
    pub disk_write_bps: f64,

    pub top_processes: Vec<ProcessInfo>,
}

impl MetricsSnapshot {
    pub fn lerp(&self, target: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp_f32 = |a: f32, b: f32| a + (b - a) * t;
        let lerp_f64 = |a: f64, b: f64| a + (b - a) * (t as f64);
        let lerp_opt = |a: Option<f32>, b: Option<f32>| match (a, b) {
            (Some(x), Some(y)) => Some(lerp_f32(x, y)),
            (_, Some(y)) => Some(y),
            _ => None,
        };

        let mut out = target.clone();
        out.cpu_usage_pct = lerp_f32(self.cpu_usage_pct, target.cpu_usage_pct);
        out.cpu_freq_ghz = lerp_opt(self.cpu_freq_ghz, target.cpu_freq_ghz);
        out.cpu_temp_c = lerp_opt(self.cpu_temp_c, target.cpu_temp_c);
        out.ram_usage_pct = lerp_f32(self.ram_usage_pct, target.ram_usage_pct);
        out.ram_used_gb = lerp_f32(self.ram_used_gb, target.ram_used_gb);
        out.gpu_usage_pct = lerp_opt(self.gpu_usage_pct, target.gpu_usage_pct);
        out.gpu_mem_used_mb = lerp_opt(self.gpu_mem_used_mb, target.gpu_mem_used_mb);
        out.gpu_mem_pct = lerp_opt(self.gpu_mem_pct, target.gpu_mem_pct);
        out.gpu_temp_c = lerp_opt(self.gpu_temp_c, target.gpu_temp_c);
        out.gpu_power_w = lerp_opt(self.gpu_power_w, target.gpu_power_w);
        out.net_up_bps = lerp_f64(self.net_up_bps, target.net_up_bps);
        out.net_down_bps = lerp_f64(self.net_down_bps, target.net_down_bps);
        out.disk_read_bps = lerp_f64(self.disk_read_bps, target.disk_read_bps);
        out.disk_write_bps = lerp_f64(self.disk_write_bps, target.disk_write_bps);
        out
    }

    /// Returns continuous normalized thermal/load intensity in `0.0..=1.0`
    /// used for smooth White (0.0) -> Yellow (0.5) -> Red (1.0) color transitions.
    pub fn heat_ratio(&self, kind: MetricKind, item: &MetricItemConfig) -> f32 {
        let ramp = |val: f32, start: f32, end: f32| -> f32 {
            if end <= start {
                return 0.0;
            }
            ((val - start) / (end - start)).clamp(0.0, 1.0)
        };

        match kind {
            MetricKind::CpuUsage
            | MetricKind::RamUsage
            | MetricKind::GpuUsage
            | MetricKind::GpuMem => {
                let Some(v) = self.raw_value(kind) else {
                    return 0.0;
                };
                let crit = item.crit_threshold.unwrap_or(92.0);
                let start = (item.warn_threshold.unwrap_or(75.0) - 35.0).clamp(30.0, 60.0);
                ramp(v, start, crit)
            }
            MetricKind::GpuTemp | MetricKind::CpuTemp => {
                let Some(t) = self.raw_value(kind) else {
                    return 0.0;
                };
                let crit = item.crit_threshold.unwrap_or(86.0);
                ramp(t, 48.0, crit)
            }
            MetricKind::GpuPower => {
                let Some(w) = self.gpu_power_w else {
                    return 0.0;
                };
                ramp(w, 120.0, 480.0)
            }
            MetricKind::NetUp => {
                let link_bps = if self.net_link_tx_bps > 0 {
                    self.net_link_tx_bps as f64
                } else {
                    1_000_000_000.0 // 1 Gbps fallback
                };
                let util_pct = ((self.net_up_bps * 8.0) / link_bps * 100.0) as f32;
                ramp(util_pct, 10.0, 85.0)
            }
            MetricKind::NetDown => {
                let link_bps = if self.net_link_rx_bps > 0 {
                    self.net_link_rx_bps as f64
                } else {
                    1_000_000_000.0 // 1 Gbps fallback
                };
                let util_pct = ((self.net_down_bps * 8.0) / link_bps * 100.0) as f32;
                ramp(util_pct, 10.0, 85.0)
            }
            MetricKind::DiskRead => {
                let mb_s = (self.disk_read_bps / (1024.0 * 1024.0)) as f32;
                ramp(mb_s, 100.0, 1500.0)
            }
            MetricKind::DiskWrite => {
                let mb_s = (self.disk_write_bps / (1024.0 * 1024.0)) as f32;
                ramp(mb_s, 100.0, 1200.0)
            }
            MetricKind::CpuFreq => 0.0,
        }
    }

    pub fn raw_value(&self, kind: MetricKind) -> Option<f32> {
        match kind {
            MetricKind::CpuUsage => Some(self.cpu_usage_pct),
            MetricKind::CpuFreq => self.cpu_freq_ghz,
            MetricKind::CpuTemp => self.cpu_temp_c,
            MetricKind::RamUsage => Some(self.ram_usage_pct),
            MetricKind::GpuUsage => self.gpu_usage_pct,
            MetricKind::GpuMem => self.gpu_mem_pct,
            MetricKind::GpuTemp => self.gpu_temp_c,
            MetricKind::GpuPower => self.gpu_power_w,
            MetricKind::NetUp => Some(self.net_up_bps as f32),
            MetricKind::NetDown => Some(self.net_down_bps as f32),
            MetricKind::DiskRead => Some(self.disk_read_bps as f32),
            MetricKind::DiskWrite => Some(self.disk_write_bps as f32),
        }
    }

    pub fn format_compact(&self, kind: MetricKind, net_unit: NetworkUnit) -> String {
        match kind {
            MetricKind::CpuUsage => format_percent(self.cpu_usage_pct),
            MetricKind::CpuFreq => self
                .cpu_freq_ghz
                .map(|g| format!("{g:>3.1}G"))
                .unwrap_or_else(|| " -- ".to_string()),
            MetricKind::CpuTemp => self
                .cpu_temp_c
                .map(format_temp)
                .unwrap_or_else(|| "N/A".to_string()),
            MetricKind::RamUsage => format_percent(self.ram_usage_pct),
            MetricKind::GpuUsage => self
                .gpu_usage_pct
                .map(format_percent)
                .unwrap_or_else(|| " -- ".to_string()),
            MetricKind::GpuMem => self
                .gpu_mem_pct
                .map(format_percent)
                .unwrap_or_else(|| " -- ".to_string()),
            MetricKind::GpuTemp => self
                .gpu_temp_c
                .map(format_temp)
                .unwrap_or_else(|| " -- ".to_string()),
            MetricKind::GpuPower => self
                .gpu_power_w
                .map(|w| format!("{:>3.0}W", w.round()))
                .unwrap_or_else(|| " -- ".to_string()),
            MetricKind::NetUp => format_speed(self.net_up_bps, net_unit),
            MetricKind::NetDown => format_speed(self.net_down_bps, net_unit),
            MetricKind::DiskRead => format_speed(self.disk_read_bps, NetworkUnit::BytesPerSec),
            MetricKind::DiskWrite => format_speed(self.disk_write_bps, NetworkUnit::BytesPerSec),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RingSeries {
    buf: VecDeque<f32>,
    cap: usize,
}

impl Default for RingSeries {
    fn default() -> Self {
        Self::new(HISTORY_CAPACITY)
    }
}

impl RingSeries {
    pub fn new(cap: usize) -> Self {
        Self {
            buf: VecDeque::with_capacity(cap),
            cap,
        }
    }

    pub fn push(&mut self, value: f32) {
        if self.buf.len() >= self.cap {
            self.buf.pop_front();
        }
        self.buf.push_back(value);
    }

    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        self.buf.iter().copied()
    }

    pub fn max_value(&self, min_floor: f32) -> f32 {
        self.buf
            .iter()
            .copied()
            .fold(min_floor, |acc, v| acc.max(v))
    }
}

#[derive(Debug, Clone)]
pub struct MetricsHistory {
    pub cpu: RingSeries,
    pub ram: RingSeries,
    pub gpu: RingSeries,
    pub net_down_kbs: RingSeries,
    pub net_up_kbs: RingSeries,
}

impl Default for MetricsHistory {
    fn default() -> Self {
        Self {
            cpu: RingSeries::new(HISTORY_CAPACITY),
            ram: RingSeries::new(HISTORY_CAPACITY),
            gpu: RingSeries::new(HISTORY_CAPACITY),
            net_down_kbs: RingSeries::new(HISTORY_CAPACITY),
            net_up_kbs: RingSeries::new(HISTORY_CAPACITY),
        }
    }
}

impl MetricsHistory {
    pub fn push_snapshot(&mut self, s: &MetricsSnapshot) {
        self.cpu.push(s.cpu_usage_pct);
        self.ram.push(s.ram_usage_pct);
        self.gpu.push(s.gpu_usage_pct.unwrap_or(0.0));
        self.net_down_kbs.push((s.net_down_bps / 1024.0) as f32);
        self.net_up_kbs.push((s.net_up_bps / 1024.0) as f32);
    }
}

pub fn format_percent(pct: f32) -> String {
    let clamped = pct.clamp(0.0, 100.0).round() as u32;
    format!("{clamped}%")
}

pub fn format_temp(c: f32) -> String {
    let rounded = c.round() as i32;
    format!("{rounded}°C")
}

pub fn format_speed(bytes_per_sec: f64, unit: NetworkUnit) -> String {
    let (val, suffixes) = match unit {
        NetworkUnit::BytesPerSec => (bytes_per_sec.max(0.0), ["K", "M", "G"]),
        NetworkUnit::BitsPerSec => (bytes_per_sec.max(0.0) * 8.0, ["k", "M", "G"]),
    };

    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;

    if val < 10.0 * KB {
        format!("{:.1}{}", val / KB, suffixes[0])
    } else if val < MB {
        format!("{:.0}{}", val / KB, suffixes[0])
    } else if val < 10.0 * MB {
        format!("{:.1}{}", val / MB, suffixes[1])
    } else if val < GB {
        format!("{:.0}{}", val / MB, suffixes[1])
    } else {
        format!("{:.1}{}", val / GB, suffixes[2])
    }
}

pub fn format_link_speed(bits_per_sec: u64) -> String {
    if bits_per_sec == 0 {
        return "--".to_string();
    }
    let bps = bits_per_sec as f64;
    if bps >= 1_000_000_000.0 {
        let gbps = bps / 1_000_000_000.0;
        if (gbps - gbps.round()).abs() < 0.05 {
            format!("{:.0} Gbps", gbps.round())
        } else {
            format!("{gbps:.1} Gbps")
        }
    } else if bps >= 1_000_000.0 {
        format!("{:.0} Mbps", bps / 1_000_000.0)
    } else {
        format!("{:.0} Kbps", bps / 1_000.0)
    }
}

pub fn format_bytes_human(bytes: u64) -> String {
    let b = bytes as f64;
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.1} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_formatting_fixed_width() {
        assert_eq!(format_speed(0.0, NetworkUnit::BytesPerSec), "0.0K");
        assert_eq!(format_speed(512.0, NetworkUnit::BytesPerSec), "0.5K");
        assert_eq!(format_speed(1536.0, NetworkUnit::BytesPerSec), "1.5K");
        assert_eq!(
            format_speed(12.4 * 1024.0 * 1024.0, NetworkUnit::BytesPerSec),
            "12M"
        );
        assert_eq!(
            format_speed(1024.0 * 1024.0, NetworkUnit::BitsPerSec),
            "8.0M"
        );
    }

    #[test]
    fn ring_series_respects_capacity() {
        let mut ring = RingSeries::new(3);
        ring.push(1.0);
        ring.push(2.0);
        ring.push(3.0);
        ring.push(4.0);
        let vals: Vec<f32> = ring.iter().collect();
        assert_eq!(vals, vec![2.0, 3.0, 4.0]);
        assert_eq!(ring.max_value(1.0), 4.0);
    }

    #[test]
    fn heat_ratio_scales_with_negotiated_nic_speed() {
        let mut snap = MetricsSnapshot {
            net_link_rx_bps: 1_000_000_000, // 1 Gbps
            ..Default::default()
        };
        let item = MetricItemConfig {
            kind: MetricKind::NetDown,
            enabled: true,
            warn_threshold: None,
            crit_threshold: None,
        };
        // 5 MB/s = 40 Mbps = 4% of 1 Gbps -> 0.0 (white)
        snap.net_down_bps = 5.0 * 1024.0 * 1024.0;
        assert_eq!(snap.heat_ratio(MetricKind::NetDown, &item), 0.0);

        // 62.5 MB/s = 500 Mbps = 50% of 1 Gbps -> mid yellow zone (~0.53)
        snap.net_down_bps = 62_500_000.0;
        let mid = snap.heat_ratio(MetricKind::NetDown, &item);
        assert!(mid > 0.45 && mid < 0.65, "mid was {mid}");

        // Same 62.5 MB/s on a 10 Gbps NIC = 5% -> 0.0 (white)
        snap.net_link_rx_bps = 10_000_000_000;
        assert_eq!(snap.heat_ratio(MetricKind::NetDown, &item), 0.0);
        assert_eq!(format_link_speed(10_000_000_000), "10 Gbps");
        assert_eq!(format_link_speed(2_500_000_000), "2.5 Gbps");
    }
}
