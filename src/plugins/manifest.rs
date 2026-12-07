use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// Minimum allowed polling interval enforced by the host to prevent CPU abuse.
pub const HOST_MIN_INTERVAL_MS: u64 = 500;
/// Default memory cap for each sandboxed plugin process (128 MiB).
pub const DEFAULT_PLUGIN_MEMORY_MB: usize = 128;
/// Hard ceiling for plugin memory cap (256 MiB).
pub const MAX_PLUGIN_MEMORY_MB: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginPermission {
    /// Register custom items in the Windows taskbar strip.
    BarMetrics,
    /// Add custom cards to the popup popover.
    PopoverCards,
    /// Expose a declarative configuration window in Settings -> Plugins.
    CustomSettingsWindow,
    /// Receive a read-only snapshot of host system metrics on each poll.
    ReadHostMetrics,
    /// Read/write files strictly inside `%APPDATA%/HachimiMonitor/plugin_data/<id>/`.
    FilesystemPluginData,
    /// Declare outbound network access (displayed with elevated review notice).
    Network,
    /// Send rate-limited Windows desktop notifications (medium risk).
    Notifications,
    /// Copy text to clipboard strictly in response to a user-clicked card action (medium risk).
    ClipboardWrite,
    /// Allow spawning child processes inside the plugin's Job Object (high risk).
    ProcessSpawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionRisk {
    Low,
    Medium,
    High,
}

impl PluginPermission {
    pub fn as_str(&self) -> &'static str {
        match self {
            PluginPermission::BarMetrics => "bar_metrics",
            PluginPermission::PopoverCards => "popover_cards",
            PluginPermission::CustomSettingsWindow => "custom_settings_window",
            PluginPermission::ReadHostMetrics => "read_host_metrics",
            PluginPermission::FilesystemPluginData => "filesystem_plugin_data",
            PluginPermission::Network => "network",
            PluginPermission::Notifications => "notifications",
            PluginPermission::ClipboardWrite => "clipboard_write",
            PluginPermission::ProcessSpawn => "process_spawn",
        }
    }

    pub fn risk(&self) -> PermissionRisk {
        match self {
            PluginPermission::BarMetrics
            | PluginPermission::PopoverCards
            | PluginPermission::CustomSettingsWindow
            | PluginPermission::ReadHostMetrics
            | PluginPermission::FilesystemPluginData => PermissionRisk::Low,
            PluginPermission::Network
            | PluginPermission::Notifications
            | PluginPermission::ClipboardWrite => PermissionRisk::Medium,
            PluginPermission::ProcessSpawn => PermissionRisk::High,
        }
    }

    pub fn i18n_key(&self) -> &'static str {
        match self {
            PluginPermission::BarMetrics => "perm_bar_metrics",
            PluginPermission::PopoverCards => "perm_popover_cards",
            PluginPermission::CustomSettingsWindow => "perm_custom_settings",
            PluginPermission::ReadHostMetrics => "perm_read_host_metrics",
            PluginPermission::FilesystemPluginData => "perm_fs_plugin_data",
            PluginPermission::Network => "perm_network",
            PluginPermission::Notifications => "perm_notifications",
            PluginPermission::ClipboardWrite => "perm_clipboard_write",
            PluginPermission::ProcessSpawn => "perm_process_spawn",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingFieldKind {
    Toggle,
    Number,
    Select,
    Text,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSettingField {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub kind: SettingFieldKind,
    #[serde(default)]
    pub default: Option<toml::Value>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeclaredMetric {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// Relative path to the executable inside the plugin directory.
    pub entry: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default = "default_interval_ms")]
    pub min_interval_ms: u64,
    #[serde(default = "default_memory_mb")]
    pub max_memory_mb: usize,
    #[serde(default)]
    pub permissions: Vec<PluginPermission>,
    #[serde(default)]
    pub bar_metrics: Vec<DeclaredMetric>,
    #[serde(default)]
    pub settings_schema: Vec<PluginSettingField>,
}

fn default_interval_ms() -> u64 {
    2000
}

fn default_memory_mb() -> usize {
    DEFAULT_PLUGIN_MEMORY_MB
}

#[derive(Debug, Clone)]
pub struct LoadedPluginManifest {
    pub manifest: PluginManifest,
    pub dir: PathBuf,
    pub resolved_entry: PathBuf,
}

impl PluginManifest {
    pub fn normalized_permissions(&self) -> BTreeSet<PluginPermission> {
        self.permissions.iter().copied().collect()
    }

    pub fn effective_interval_ms(&self) -> u64 {
        self.min_interval_ms.max(HOST_MIN_INTERVAL_MS)
    }

    pub fn effective_memory_bytes(&self) -> usize {
        self.max_memory_mb
            .clamp(32, MAX_PLUGIN_MEMORY_MB)
            .saturating_mul(1024 * 1024)
    }

    pub fn has_permission(&self, perm: PluginPermission) -> bool {
        self.permissions.contains(&perm)
    }
}

/// Validates a plugin ID: 2..=48 ASCII lowercase letters, digits, `-`, or `_`.
pub fn is_valid_plugin_id(id: &str) -> bool {
    let len = id.len();
    if !(2..=48).contains(&len) {
        return false;
    }
    id.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Validates a relative entry path and guarantees it resolves strictly inside `plugin_dir`.
pub fn resolve_safe_entry(plugin_dir: &Path, entry: &str) -> Result<PathBuf, String> {
    if entry.trim().is_empty() {
        return Err("entry path is empty".into());
    }
    let rel = Path::new(entry);
    if rel.is_absolute() {
        return Err("entry path must be relative to the plugin directory".into());
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("entry path cannot escape the plugin directory".into());
            }
        }
    }

    let canon_dir = plugin_dir
        .canonicalize()
        .map_err(|e| format!("failed to canonicalize plugin dir: {e}"))?;
    let candidate = plugin_dir.join(rel);
    let canon_entry = candidate
        .canonicalize()
        .map_err(|e| format!("entry binary not found ({entry}): {e}"))?;

    if !canon_entry.starts_with(&canon_dir) {
        return Err("resolved entry path escapes plugin directory".into());
    }
    if !canon_entry.is_file() {
        return Err("entry path is not a regular file".into());
    }
    Ok(canon_entry)
}

pub fn load_manifest_from_dir(plugin_dir: &Path) -> Result<LoadedPluginManifest, String> {
    let manifest_path = plugin_dir.join("plugin.toml");
    let raw = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read plugin.toml: {e}"))?;
    let manifest: PluginManifest =
        toml::from_str(&raw).map_err(|e| format!("invalid plugin.toml: {e}"))?;

    if !is_valid_plugin_id(&manifest.id) {
        return Err(format!(
            "invalid plugin id '{}': use 2-48 lowercase ascii chars, digits, '-' or '_'",
            manifest.id
        ));
    }
    if manifest.name.trim().is_empty() {
        return Err("plugin name cannot be empty".into());
    }
    let resolved_entry = resolve_safe_entry(plugin_dir, &manifest.entry)?;

    Ok(LoadedPluginManifest {
        manifest,
        dir: plugin_dir.to_path_buf(),
        resolved_entry,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_id_validation() {
        assert!(is_valid_plugin_id("battery-pro"));
        assert!(is_valid_plugin_id("weather_01"));
        assert!(!is_valid_plugin_id("a"));
        assert!(!is_valid_plugin_id("../evil"));
        assert!(!is_valid_plugin_id("UpperCase"));
        assert!(!is_valid_plugin_id("has space"));
    }

    #[test]
    fn entry_path_rejects_traversal() {
        let dir = std::env::temp_dir();
        assert!(resolve_safe_entry(&dir, "..\\cmd.exe").is_err());
        assert!(resolve_safe_entry(&dir, "C:\\Windows\\System32\\cmd.exe").is_err());
        assert!(resolve_safe_entry(&dir, "").is_err());
    }

    #[test]
    fn manifest_toml_parses_permissions_and_schema() {
        let raw = r#"
id = "sample-sensor"
name = "Sample Sensor"
version = "0.1.0"
author = "dev"
description = "Demo"
entry = "sensor.exe"
min_interval_ms = 100
permissions = ["bar_metrics", "popover_cards", "custom_settings_window"]

[[bar_metrics]]
id = "temp"
label = "EXT"
display_name = "External Temp"

[[settings_schema]]
key = "unit"
label = "Unit"
kind = "select"
default = "C"
options = ["C", "F"]
"#;
        let m: PluginManifest = toml::from_str(raw).unwrap();
        assert_eq!(m.id, "sample-sensor");
        assert_eq!(m.effective_interval_ms(), HOST_MIN_INTERVAL_MS);
        assert!(m.has_permission(PluginPermission::BarMetrics));
        assert_eq!(m.settings_schema.len(), 1);
    }
}
