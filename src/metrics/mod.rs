pub mod cpu_mem;
pub mod disk;
pub mod gpu;
pub mod model;
pub mod network;
pub mod pawnio;

use crate::config::{AppConfig, MetricKind};
use crate::metrics::cpu_mem::{CpuMemCollector, collect_top_processes};
use crate::metrics::disk::DiskCollector;
use crate::metrics::gpu::GpuCollector;
use crate::metrics::model::{MetricsHistory, MetricsSnapshot};
use crate::metrics::network::NetworkCollector;
use crate::metrics::pawnio::CpuTempCollector;
use crate::plugins::PluginHost;
use parking_lot::RwLock;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct SharedMetrics {
    pub snapshot: MetricsSnapshot,
    pub history: MetricsHistory,
    pub seq: u64,
}

pub fn spawn_collector_thread(
    config: Arc<RwLock<AppConfig>>,
    metrics: Arc<RwLock<SharedMetrics>>,
    plugin_host: Arc<PluginHost>,
    popover_open: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    on_update: impl Fn() + Send + 'static,
) {
    std::thread::Builder::new()
        .name("hachimi-collector".to_string())
        .spawn(move || {
            let mut cpu_mem = CpuMemCollector::new();
            let mut cpu_temp_col = CpuTempCollector::new();
            let mut net = NetworkCollector::new();
            let gpu = GpuCollector::new();
            let disk = DiskCollector::new();

            // Wait briefly so initial deltas have a baseline
            std::thread::sleep(Duration::from_millis(250));

            while running.load(Ordering::Relaxed) {
                let tick_start = Instant::now();
                let (
                    interval_ms,
                    net_adapter,
                    cpu_temp_offset,
                    need_freq,
                    need_gpu,
                    need_disk,
                    show_procs,
                ) = {
                    let cfg = config.read();
                    let pop = popover_open.load(Ordering::Relaxed);
                    (
                        cfg.refresh_interval_ms.clamp(250, 5000),
                        cfg.network_adapter.clone(),
                        cfg.cpu_temp_offset_c,
                        pop || cfg.is_enabled(MetricKind::CpuFreq),
                        pop || cfg.is_enabled(MetricKind::GpuUsage)
                            || cfg.is_enabled(MetricKind::GpuMem)
                            || cfg.is_enabled(MetricKind::GpuTemp)
                            || cfg.is_enabled(MetricKind::GpuPower),
                        pop || cfg.is_enabled(MetricKind::DiskRead)
                            || cfg.is_enabled(MetricKind::DiskWrite),
                        pop,
                    )
                };

                let cpu_usage_pct = cpu_mem.sample_cpu_usage();
                let cpu_freq_ghz = if need_freq {
                    cpu_mem.sample_cpu_freq_ghz()
                } else {
                    None
                };
                let (cpu_temp_c, cpu_temp_source) = cpu_temp_col.sample(cpu_temp_offset);
                let cpu_power_w = cpu_temp_col.sample_power_w();
                let (ram_usage_pct, ram_used_gb, ram_total_gb) = cpu_mem.sample_memory();

                let gpu_sample = if need_gpu {
                    gpu.sample()
                } else {
                    Default::default()
                };

                let net_sample = Some(net.sample(net_adapter.as_deref()));

                let (disk_read_bps, disk_write_bps) =
                    if need_disk { disk.sample() } else { (0.0, 0.0) };

                let top_processes = if show_procs {
                    collect_top_processes(5)
                } else {
                    Vec::new()
                };

                let snapshot = MetricsSnapshot {
                    cpu_usage_pct,
                    cpu_freq_ghz,
                    cpu_temp_c,
                    cpu_temp_source,
                    cpu_power_w,
                    ram_usage_pct,
                    ram_used_gb,
                    ram_total_gb,
                    gpu_name: gpu_sample.name,
                    gpu_usage_pct: gpu_sample.usage_pct,
                    gpu_mem_used_mb: gpu_sample.mem_used_mb,
                    gpu_mem_total_mb: gpu_sample.mem_total_mb,
                    gpu_mem_pct: gpu_sample.mem_pct,
                    gpu_temp_c: gpu_sample.temp_c,
                    gpu_power_w: gpu_sample.power_w,
                    gpu_fan_pct: gpu_sample.fan_pct,
                    net_up_bps: net_sample.as_ref().map(|n| n.up_bps).unwrap_or(0.0),
                    net_down_bps: net_sample.as_ref().map(|n| n.down_bps).unwrap_or(0.0),
                    net_link_tx_bps: net_sample.as_ref().map(|n| n.link_tx_bps).unwrap_or(0),
                    net_link_rx_bps: net_sample.as_ref().map(|n| n.link_rx_bps).unwrap_or(0),
                    net_total_sent_bytes: net_sample
                        .as_ref()
                        .map(|n| n.total_sent_bytes)
                        .unwrap_or(0),
                    net_total_recv_bytes: net_sample
                        .as_ref()
                        .map(|n| n.total_recv_bytes)
                        .unwrap_or(0),
                    available_adapters: net_sample.map(|n| n.adapters).unwrap_or_default(),
                    disk_read_bps,
                    disk_write_bps,
                    top_processes,
                };

                {
                    let cfg_clone = config.read().clone();
                    let _ = plugin_host.poll_due_plugins(&cfg_clone, &snapshot);
                }

                {
                    let mut guard = metrics.write();
                    guard.history.push_snapshot(&snapshot);
                    guard.snapshot = snapshot;
                    guard.seq = guard.seq.wrapping_add(1);
                }

                on_update();

                let elapsed = tick_start.elapsed();
                let target = Duration::from_millis(interval_ms);
                if let Some(remain) = target.checked_sub(elapsed) {
                    // Sleep in small slices so shutdown is responsive
                    let mut slept = Duration::ZERO;
                    while slept < remain && running.load(Ordering::Relaxed) {
                        let step = (remain - slept).min(Duration::from_millis(100));
                        std::thread::sleep(step);
                        slept += step;
                    }
                }
            }
            plugin_host.shutdown_all();
        })
        .expect("failed to spawn collector thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_hardware_collectors_smoke_test() {
        let mut cpu_mem = CpuMemCollector::new();
        std::thread::sleep(Duration::from_millis(120));
        let cpu = cpu_mem.sample_cpu_usage();
        let (ram_pct, ram_used, ram_total) = cpu_mem.sample_memory();
        let gpu = GpuCollector::new().sample();
        let mut net = NetworkCollector::new();
        std::thread::sleep(Duration::from_millis(100));
        let net_s = net.sample(None);

        println!(
            "CPU: {cpu:.1}%, RAM: {ram_pct:.1}% ({ram_used:.1}/{ram_total:.1} GB), GPU: {} ({:?}% {:?}°C {:?}W), Adapters: {:?}",
            gpu.name, gpu.usage_pct, gpu.temp_c, gpu.power_w, net_s.adapters
        );

        assert!((0.0..=100.0).contains(&cpu));
        assert!(ram_total > 1.0 && ram_pct > 0.0);
        assert!(!gpu.name.is_empty());
    }
}
