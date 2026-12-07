use crate::plugins::manifest::PluginPermission;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_WRITE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
};
use windows::core::PCWSTR;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MetricKind {
    CpuUsage,
    CpuFreq,
    CpuTemp,
    RamUsage,
    GpuUsage,
    GpuMem,
    GpuTemp,
    GpuPower,
    NetUp,
    NetDown,
    DiskRead,
    DiskWrite,
}

impl MetricKind {
    pub fn i18n_key(&self) -> &'static str {
        match self {
            MetricKind::CpuUsage => "metric_cpu_usage",
            MetricKind::CpuFreq => "metric_cpu_freq",
            MetricKind::CpuTemp => "metric_cpu_temp",
            MetricKind::RamUsage => "metric_ram_usage",
            MetricKind::GpuUsage => "metric_gpu_usage",
            MetricKind::GpuMem => "metric_gpu_mem",
            MetricKind::GpuTemp => "metric_gpu_temp",
            MetricKind::GpuPower => "metric_gpu_power",
            MetricKind::NetUp => "metric_net_up",
            MetricKind::NetDown => "metric_net_down",
            MetricKind::DiskRead => "metric_disk_read",
            MetricKind::DiskWrite => "metric_disk_write",
        }
    }

    pub fn display_name(&self, lang: &str) -> String {
        crate::i18n::tr(lang, self.i18n_key())
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            MetricKind::CpuUsage => "CPU",
            MetricKind::CpuFreq => "FRQ",
            MetricKind::CpuTemp => "CT",
            MetricKind::RamUsage => "MEM",
            MetricKind::GpuUsage => "GPU",
            MetricKind::GpuMem => "VRM",
            MetricKind::GpuTemp => "GT",
            MetricKind::GpuPower => "PWR",
            MetricKind::NetUp => "↑",
            MetricKind::NetDown => "↓",
            MetricKind::DiskRead => "R",
            MetricKind::DiskWrite => "W",
        }
    }

    pub fn order_key(&self) -> String {
        format!("builtin:{self:?}")
    }

    pub fn all() -> &'static [MetricKind] {
        &[
            MetricKind::CpuUsage,
            MetricKind::RamUsage,
            MetricKind::GpuUsage,
            MetricKind::GpuTemp,
            MetricKind::NetUp,
            MetricKind::NetDown,
            MetricKind::GpuMem,
            MetricKind::GpuPower,
            MetricKind::CpuFreq,
            MetricKind::DiskRead,
            MetricKind::DiskWrite,
            MetricKind::CpuTemp,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MetricItemConfig {
    pub kind: MetricKind,
    pub enabled: bool,
    pub warn_threshold: Option<f32>,
    pub crit_threshold: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutMode {
    DualRow,
    SingleRow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnchorMode {
    TaskbarTrayLeft,
    TaskbarLeft,
    Floating { x: i32, y: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetworkUnit {
    BytesPerSec,
    BitsPerSec,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarVisualMode {
    #[default]
    TextHeat,
    ProgressBar,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BarTextEffect {
    #[default]
    None,
    Shadow,
    Outline,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PluginUserRecord {
    pub enabled: bool,
    pub granted_permissions: Vec<PluginPermission>,
    pub disabled_bar_metrics: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub metrics: Vec<MetricItemConfig>,
    pub layout_mode: LayoutMode,
    pub refresh_interval_ms: u64,
    pub anchor_mode: AnchorMode,
    pub taskbar_offset_x: i32,
    pub taskbar_offset_y: i32,
    pub hide_on_fullscreen: bool,
    pub click_through: bool,
    pub auto_start: bool,
    pub theme_mode: ThemeMode,
    pub bg_opacity: f32,
    pub font_size: f32,
    pub font_family: String,
    pub network_adapter: Option<String>,
    pub network_unit: NetworkUnit,
    pub visible: bool,
    pub smooth_animation: bool,
    pub cpu_temp_offset_c: i32,
    pub language: String,
    pub bar_visual_mode: BarVisualMode,
    /// Optional `#RRGGBB` base text color for the taskbar (`None` = follow taskbar theme).
    pub bar_text_color: Option<String>,
    pub bar_text_effect: BarTextEffect,
    pub plugins: BTreeMap<String, PluginUserRecord>,
    /// Unified display order for built-in (`builtin:<Kind>`) and plugin (`plugin:<pid>:<mid>`) taskbar metrics.
    pub metric_order: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            metrics: vec![
                MetricItemConfig {
                    kind: MetricKind::CpuUsage,
                    enabled: true,
                    warn_threshold: Some(75.0),
                    crit_threshold: Some(90.0),
                },
                MetricItemConfig {
                    kind: MetricKind::RamUsage,
                    enabled: true,
                    warn_threshold: Some(80.0),
                    crit_threshold: Some(92.0),
                },
                MetricItemConfig {
                    kind: MetricKind::GpuUsage,
                    enabled: true,
                    warn_threshold: Some(80.0),
                    crit_threshold: Some(95.0),
                },
                MetricItemConfig {
                    kind: MetricKind::GpuTemp,
                    enabled: true,
                    warn_threshold: Some(75.0),
                    crit_threshold: Some(85.0),
                },
                MetricItemConfig {
                    kind: MetricKind::NetUp,
                    enabled: true,
                    warn_threshold: None,
                    crit_threshold: None,
                },
                MetricItemConfig {
                    kind: MetricKind::NetDown,
                    enabled: true,
                    warn_threshold: None,
                    crit_threshold: None,
                },
                MetricItemConfig {
                    kind: MetricKind::GpuMem,
                    enabled: false,
                    warn_threshold: Some(80.0),
                    crit_threshold: Some(92.0),
                },
                MetricItemConfig {
                    kind: MetricKind::GpuPower,
                    enabled: false,
                    warn_threshold: None,
                    crit_threshold: None,
                },
                MetricItemConfig {
                    kind: MetricKind::CpuFreq,
                    enabled: false,
                    warn_threshold: None,
                    crit_threshold: None,
                },
                MetricItemConfig {
                    kind: MetricKind::DiskRead,
                    enabled: false,
                    warn_threshold: None,
                    crit_threshold: None,
                },
                MetricItemConfig {
                    kind: MetricKind::DiskWrite,
                    enabled: false,
                    warn_threshold: None,
                    crit_threshold: None,
                },
                MetricItemConfig {
                    kind: MetricKind::CpuTemp,
                    enabled: false,
                    warn_threshold: Some(75.0),
                    crit_threshold: Some(88.0),
                },
            ],
            layout_mode: LayoutMode::DualRow,
            refresh_interval_ms: 1000,
            anchor_mode: AnchorMode::TaskbarTrayLeft,
            taskbar_offset_x: 2,
            taskbar_offset_y: 0,
            hide_on_fullscreen: true,
            click_through: false,
            auto_start: false,
            theme_mode: ThemeMode::System,
            bg_opacity: 0.0,
            font_size: 11.5,
            font_family: "Consolas".to_string(),
            network_adapter: None,
            network_unit: NetworkUnit::BytesPerSec,
            visible: true,
            smooth_animation: true,
            cpu_temp_offset_c: 0,
            language: "zh-CN".to_string(),
            bar_visual_mode: BarVisualMode::TextHeat,
            bar_text_color: None,
            bar_text_effect: BarTextEffect::None,
            plugins: BTreeMap::new(),
            metric_order: Vec::new(),
        }
    }
}

impl AppConfig {
    pub fn app_root_dir() -> PathBuf {
        if let Some(proj) = ProjectDirs::from("com", "HachimiMonitor", "HachimiMonitor") {
            proj.config_dir().to_path_buf()
        } else {
            PathBuf::from(".")
        }
    }

    pub fn config_path() -> PathBuf {
        if let Some(proj) = ProjectDirs::from("com", "HachimiMonitor", "HachimiMonitor") {
            proj.config_dir().join("config.toml")
        } else {
            PathBuf::from("hachimi_monitor_config.toml")
        }
    }

    pub fn plugins_dir() -> PathBuf {
        Self::app_root_dir().join("plugins")
    }

    pub fn plugin_data_dir(plugin_id: &str) -> PathBuf {
        Self::app_root_dir().join("plugin_data").join(plugin_id)
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let legacy_path = ProjectDirs::from("com", "SysPulse", "SysPulse")
            .map(|p| p.config_dir().join("config.toml"));
        let mut cfg = match fs::read_to_string(&path) {
            Ok(content) => toml::from_str::<AppConfig>(&content).unwrap_or_default(),
            Err(_) => {
                // Smoothly migrate existing user settings (font, layout, NIC) if previously saved
                if let Some(lp) = legacy_path {
                    if let Ok(old) = fs::read_to_string(lp) {
                        toml::from_str::<AppConfig>(&old).unwrap_or_default()
                    } else {
                        Self::default()
                    }
                } else {
                    Self::default()
                }
            }
        };
        cfg.ensure_all_metrics_present();
        cfg.auto_start = is_auto_start_enabled();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create config dir failed: {e}"))?;
        }
        let content =
            toml::to_string_pretty(self).map_err(|e| format!("serialize config failed: {e}"))?;
        let tmp_path = path.with_extension("toml.tmp");
        fs::write(&tmp_path, content).map_err(|e| format!("write tmp config failed: {e}"))?;
        fs::rename(&tmp_path, &path).map_err(|e| format!("replace config failed: {e}"))?;
        Ok(())
    }

    pub fn ensure_all_metrics_present(&mut self) {
        for &kind in MetricKind::all() {
            if !self.metrics.iter().any(|m| m.kind == kind) {
                self.metrics.push(MetricItemConfig {
                    kind,
                    enabled: false,
                    warn_threshold: None,
                    crit_threshold: None,
                });
            }
        }
    }

    pub fn is_enabled(&self, kind: MetricKind) -> bool {
        self.metrics
            .iter()
            .find(|m| m.kind == kind)
            .map(|m| m.enabled)
            .unwrap_or(false)
    }

    pub fn enabled_metrics(&self) -> Vec<&MetricItemConfig> {
        self.metrics.iter().filter(|m| m.enabled).collect()
    }

    pub fn toggle_metric(&mut self, kind: MetricKind) {
        if let Some(item) = self.metrics.iter_mut().find(|m| m.kind == kind) {
            item.enabled = !item.enabled;
        }
    }

    pub fn plugin_metric_key(plugin_id: &str, metric_id: &str) -> String {
        format!("plugin:{plugin_id}:{metric_id}")
    }

    pub fn is_plugin_metric_enabled(&self, plugin_id: &str, metric_id: &str) -> bool {
        !self
            .plugins
            .get(plugin_id)
            .is_some_and(|r| r.disabled_bar_metrics.iter().any(|x| x == metric_id))
    }

    pub fn toggle_plugin_metric(&mut self, plugin_id: &str, metric_id: &str) {
        let rec = self.plugins.entry(plugin_id.to_string()).or_default();
        if let Some(pos) = rec.disabled_bar_metrics.iter().position(|x| x == metric_id) {
            rec.disabled_bar_metrics.remove(pos);
        } else {
            rec.disabled_bar_metrics.push(metric_id.to_string());
        }
    }

    /// Resolves the unified display order across all built-in metrics and the given plugin metric keys.
    pub fn resolved_metric_order(&self, plugin_keys: &[String]) -> Vec<String> {
        let builtin_keys: Vec<String> = self.metrics.iter().map(|m| m.kind.order_key()).collect();
        let mut out = Vec::with_capacity(builtin_keys.len() + plugin_keys.len());

        for key in &self.metric_order {
            let valid =
                builtin_keys.iter().any(|k| k == key) || plugin_keys.iter().any(|k| k == key);
            if valid && !out.iter().any(|k| k == key) {
                out.push(key.clone());
            }
        }
        for key in &builtin_keys {
            if !out.iter().any(|k| k == key) {
                out.push(key.clone());
            }
        }
        for key in plugin_keys {
            if !out.iter().any(|k| k == key) {
                out.push(key.clone());
            }
        }
        out
    }

    /// Moves an item within the unified metric order, persisting both `metric_order`
    /// and the relative order of `self.metrics`.
    pub fn move_metric_in_order(&mut self, current_order: &[String], idx: usize, up: bool) {
        let mut order = current_order.to_vec();
        if up && idx > 0 && idx < order.len() {
            order.swap(idx, idx - 1);
        } else if !up && idx + 1 < order.len() {
            order.swap(idx, idx + 1);
        } else {
            return;
        }

        // Preserve any keys from previously configured (currently unloaded) plugins at the end.
        for existing in &self.metric_order {
            if !order.iter().any(|k| k == existing) {
                order.push(existing.clone());
            }
        }
        self.metric_order = order;

        // Keep `self.metrics` in sync with the relative order of built-in keys.
        self.metrics.sort_by_key(|m| {
            let key = m.kind.order_key();
            self.metric_order
                .iter()
                .position(|k| k == &key)
                .unwrap_or(usize::MAX)
        });
    }

    #[allow(dead_code)]
    pub fn move_metric(&mut self, idx: usize, up: bool) {
        if up && idx > 0 && idx < self.metrics.len() {
            self.metrics.swap(idx, idx - 1);
        } else if !up && idx + 1 < self.metrics.len() {
            self.metrics.swap(idx, idx + 1);
        }
    }
}

const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const TASK_NAME: &str = "HachimiMonitor";

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn remove_legacy_run_key() {
    unsafe {
        let subkey = to_wide(RUN_KEY_PATH);
        let mut hkey = Default::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_WRITE,
            &mut hkey,
        )
        .is_ok()
        {
            for name in ["HachimiMonitor", "SysPulse"] {
                let vn = to_wide(name);
                let _ = RegDeleteValueW(hkey, PCWSTR(vn.as_ptr()));
            }
            let _ = RegCloseKey(hkey);
        }
    }
}

/// Checks whether the elevated logon Scheduled Task for HachimiMonitor exists.
pub fn is_auto_start_enabled() -> bool {
    Command::new("schtasks")
        .args(["/Query", "/TN", TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Creates or removes a Windows Scheduled Task (`/SC ONLOGON /RL HIGHEST`) so
/// HachimiMonitor starts automatically with Administrator privileges and no UAC prompt.
pub fn set_auto_start(enable: bool) -> Result<(), String> {
    remove_legacy_run_key();

    if enable {
        let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
        let tr = format!("\"{}\"", exe.display());
        let out = Command::new("schtasks")
            .args([
                "/Create", "/F", "/TN", TASK_NAME, "/TR", &tr, "/SC", "ONLOGON", "/RL", "HIGHEST",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("schtasks create failed: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "schtasks create exited with {:?}",
                out.status.code()
            ));
        }
        Ok(())
    } else {
        let _ = Command::new("schtasks")
            .args(["/Delete", "/F", "/TN", TASK_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = AppConfig::default();
        let text = toml::to_string_pretty(&cfg).expect("serialize");
        let parsed: AppConfig = toml::from_str(&text).expect("deserialize");
        assert_eq!(parsed.layout_mode, LayoutMode::DualRow);
        assert_eq!(parsed.refresh_interval_ms, 1000);
        assert_eq!(parsed.metrics.len(), cfg.metrics.len());
    }

    #[test]
    fn toggle_and_reorder_metrics() {
        let mut cfg = AppConfig::default();
        assert!(cfg.is_enabled(MetricKind::CpuUsage));
        cfg.toggle_metric(MetricKind::CpuUsage);
        assert!(!cfg.is_enabled(MetricKind::CpuUsage));

        let first = cfg.metrics[0].kind;
        let second = cfg.metrics[1].kind;
        cfg.move_metric(1, true);
        assert_eq!(cfg.metrics[0].kind, second);
        assert_eq!(cfg.metrics[1].kind, first);
    }

    #[test]
    fn unified_metric_order_mixes_builtin_and_plugin() {
        let mut cfg = AppConfig::default();
        let pk = AppConfig::plugin_metric_key("cpu-power", "cpu_pkg_power");
        let order0 = cfg.resolved_metric_order(std::slice::from_ref(&pk));
        assert_eq!(order0.last(), Some(&pk));

        // Move the plugin metric up by one slot (ahead of the last built-in metric).
        let last_idx = order0.len() - 1;
        cfg.move_metric_in_order(&order0, last_idx, true);
        let order1 = cfg.resolved_metric_order(std::slice::from_ref(&pk));
        assert_eq!(order1[last_idx - 1], pk);

        // Toggle plugin metric disabled and back enabled.
        assert!(cfg.is_plugin_metric_enabled("cpu-power", "cpu_pkg_power"));
        cfg.toggle_plugin_metric("cpu-power", "cpu_pkg_power");
        assert!(!cfg.is_plugin_metric_enabled("cpu-power", "cpu_pkg_power"));
        cfg.toggle_plugin_metric("cpu-power", "cpu_pkg_power");
        assert!(cfg.is_plugin_metric_enabled("cpu-power", "cpu_pkg_power"));
    }
}
