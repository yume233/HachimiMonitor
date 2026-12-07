use crate::metrics::model::MetricsSnapshot;
pub use hachimi_plugin_sdk::{
    HostMetricsView, MAX_RESPONSE_LINE_BYTES, PluginActionResponse, PluginBarMetric,
    PluginNotification, PluginNotifyLevel, PluginPollResponse, PluginPopoverCard, PluginRequest,
};

impl From<&MetricsSnapshot> for HostMetricsView {
    fn from(s: &MetricsSnapshot) -> Self {
        Self {
            cpu_usage_pct: s.cpu_usage_pct,
            cpu_freq_ghz: s.cpu_freq_ghz,
            cpu_temp_c: s.cpu_temp_c,
            cpu_power_w: s.cpu_power_w,
            ram_usage_pct: s.ram_usage_pct,
            ram_used_gb: s.ram_used_gb,
            ram_total_gb: s.ram_total_gb,
            gpu_usage_pct: s.gpu_usage_pct,
            gpu_temp_c: s.gpu_temp_c,
            gpu_power_w: s.gpu_power_w,
            net_up_bps: s.net_up_bps,
            net_down_bps: s.net_down_bps,
            disk_read_bps: s.disk_read_bps,
            disk_write_bps: s.disk_write_bps,
        }
    }
}
