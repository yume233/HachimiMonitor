pub mod manifest;
pub mod protocol;
pub mod sandbox;

use crate::config::AppConfig;
use crate::metrics::model::{MetricsSnapshot, RingSeries};
use crate::platform::tray::{NotifyLevel, send_tray_notification, write_clipboard_text};
use crate::plugins::manifest::{
    LoadedPluginManifest, PluginManifest, PluginPermission, SettingFieldKind,
    load_manifest_from_dir,
};
use crate::plugins::protocol::{
    HostMetricsView, PluginBarMetric, PluginNotification, PluginNotifyLevel, PluginPopoverCard,
    PluginRequest,
};
use crate::plugins::sandbox::SandboxedPluginProcess;
use parking_lot::{Mutex, RwLock};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_CONSECUTIVE_FAILURES: u32 = 3;
const NOTIFY_COOLDOWN: Duration = Duration::from_secs(10);
const NOTIFY_WINDOW: Duration = Duration::from_secs(60);
const NOTIFY_MAX_PER_WINDOW: usize = 3;
const CARD_FEEDBACK_TTL: Duration = Duration::from_millis(3500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginStatus {
    Disabled,
    NeedsApproval { missing: Vec<PluginPermission> },
    Running,
    Faulted(String),
    Invalid(String),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ResolvedBarMetric {
    pub plugin_id: String,
    pub plugin_name: String,
    pub metric: PluginBarMetric,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ResolvedPopoverCard {
    pub plugin_id: String,
    pub plugin_name: String,
    pub card: PluginPopoverCard,
    pub history: RingSeries,
    pub feedback: Option<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PluginSummary {
    pub id: String,
    pub manifest: Option<PluginManifest>,
    pub dir: PathBuf,
    pub status: PluginStatus,
    pub enabled: bool,
    pub granted_permissions: BTreeSet<PluginPermission>,
    pub disabled_bar_metrics: BTreeSet<String>,
    pub has_settings_window: bool,
    pub latest_metrics: Vec<PluginBarMetric>,
    pub latest_cards: Vec<PluginPopoverCard>,
}

struct ManagedPlugin {
    id: String,
    dir: PathBuf,
    loaded: Option<LoadedPluginManifest>,
    status: PluginStatus,
    process: Option<SandboxedPluginProcess>,
    last_poll: Option<Instant>,
    consecutive_failures: u32,
    settings: BTreeMap<String, toml::Value>,
    latest_metrics: Vec<PluginBarMetric>,
    latest_cards: Vec<PluginPopoverCard>,
    card_histories: BTreeMap<String, RingSeries>,
    card_feedback: BTreeMap<String, (String, Instant)>,
    notify_timestamps: VecDeque<Instant>,
}

fn check_and_record_notify_rate(timestamps: &mut VecDeque<Instant>, now: Instant) -> bool {
    while let Some(&front) = timestamps.front() {
        if now.duration_since(front) > NOTIFY_WINDOW {
            timestamps.pop_front();
        } else {
            break;
        }
    }
    if timestamps.len() >= NOTIFY_MAX_PER_WINDOW {
        return false;
    }
    if let Some(&last) = timestamps.back()
        && now.duration_since(last) < NOTIFY_COOLDOWN
    {
        return false;
    }
    timestamps.push_back(now);
    true
}

fn emit_plugin_notification(
    plugin_name: &str,
    notif: &PluginNotification,
    timestamps: &mut VecDeque<Instant>,
) {
    let now = Instant::now();
    if !check_and_record_notify_rate(timestamps, now) {
        return;
    }
    // Prefix with plugin name so untrusted plugins can never spoof OS/security alerts.
    let prefixed_title = if notif.title.is_empty() {
        format!("[{plugin_name}]")
    } else {
        format!("[{plugin_name}] {}", notif.title)
    };
    let level = match notif.level {
        PluginNotifyLevel::Info => NotifyLevel::Info,
        PluginNotifyLevel::Warn => NotifyLevel::Warn,
        PluginNotifyLevel::Error => NotifyLevel::Error,
    };
    send_tray_notification(&prefixed_title, &notif.body, level);
}

pub struct PluginHost {
    plugins_dir: PathBuf,
    inner: Mutex<BTreeMap<String, ManagedPlugin>>,
    /// Lock-free / read-optimized snapshot consumed by UI (BarView, PopoverView, SettingsView).
    snapshot: RwLock<PluginUiSnapshot>,
}

#[derive(Debug, Clone, Default)]
pub struct PluginUiSnapshot {
    pub seq: u64,
    pub summaries: Vec<PluginSummary>,
    pub active_bar_metrics: Vec<ResolvedBarMetric>,
    pub active_popover_cards: Vec<ResolvedPopoverCard>,
}

impl PluginHost {
    pub fn new(config: &AppConfig) -> Arc<Self> {
        let plugins_dir = AppConfig::plugins_dir();
        Self::new_in_dir(plugins_dir, config)
    }

    pub fn new_in_dir(plugins_dir: PathBuf, config: &AppConfig) -> Arc<Self> {
        let _ = fs::create_dir_all(&plugins_dir);
        let host = Arc::new(Self {
            plugins_dir,
            inner: Mutex::new(BTreeMap::new()),
            snapshot: RwLock::new(PluginUiSnapshot::default()),
        });
        host.rescan(config);
        host
    }

    pub fn plugins_dir(&self) -> PathBuf {
        self.plugins_dir.clone()
    }

    pub fn ui_snapshot(&self) -> PluginUiSnapshot {
        self.snapshot.read().clone()
    }

    pub fn get_plugin_manifest(&self, plugin_id: &str) -> Option<PluginManifest> {
        let map = self.inner.lock();
        map.get(plugin_id)
            .and_then(|p| p.loaded.as_ref().map(|l| l.manifest.clone()))
    }

    pub fn get_plugin_settings(&self, plugin_id: &str) -> BTreeMap<String, toml::Value> {
        let map = self.inner.lock();
        map.get(plugin_id)
            .map(|p| p.settings.clone())
            .unwrap_or_default()
    }

    /// Saves a plugin's declarative settings inside its isolated data directory and notifies
    /// the running sandbox process if active.
    pub fn update_plugin_settings(
        &self,
        plugin_id: &str,
        new_settings: BTreeMap<String, toml::Value>,
    ) -> Result<(), String> {
        let data_dir = AppConfig::plugin_data_dir(plugin_id);
        fs::create_dir_all(&data_dir).map_err(|e| format!("create plugin data dir failed: {e}"))?;
        let cfg_path = data_dir.join("config.toml");

        let mut table = toml::map::Map::new();
        for (k, v) in &new_settings {
            table.insert(k.clone(), v.clone());
        }
        let encoded = toml::to_string_pretty(&toml::Value::Table(table))
            .map_err(|e| format!("serialize plugin settings failed: {e}"))?;
        let tmp = cfg_path.with_extension("toml.tmp");
        fs::write(&tmp, encoded).map_err(|e| format!("write tmp plugin settings failed: {e}"))?;
        fs::rename(&tmp, &cfg_path).map_err(|e| format!("replace plugin settings failed: {e}"))?;

        let mut map = self.inner.lock();
        if let Some(entry) = map.get_mut(plugin_id) {
            entry.settings = new_settings.clone();
            if let Some(proc) = entry.process.as_mut() {
                let req = PluginRequest::ConfigChanged {
                    config: toml_map_to_json(&new_settings),
                };
                let _ = proc.send_config_changed(&req);
            }
        }
        Ok(())
    }

    /// Scans `%APPDATA%/HachimiMonitor/plugins/` and reconciles plugin states with `AppConfig`.
    pub fn rescan(&self, config: &AppConfig) {
        let _ = fs::create_dir_all(&self.plugins_dir);
        let mut discovered: BTreeMap<String, (PathBuf, Result<LoadedPluginManifest, String>)> =
            BTreeMap::new();

        if let Ok(entries) = fs::read_dir(&self.plugins_dir) {
            for ent in entries.flatten() {
                let path = ent.path();
                if !path.is_dir() {
                    continue;
                }
                if !path.join("plugin.toml").is_file() {
                    continue;
                }
                let fallback_id = ent.file_name().to_string_lossy().to_string();
                match load_manifest_from_dir(&path) {
                    Ok(loaded) => {
                        discovered.insert(loaded.manifest.id.clone(), (path, Ok(loaded)));
                    }
                    Err(err) => {
                        discovered.insert(fallback_id, (path, Err(err)));
                    }
                }
            }
        }

        let mut map = self.inner.lock();
        // Drop plugins whose folders were removed (Drop terminates their sandboxed process & Job).
        map.retain(|id, _| discovered.contains_key(id));

        for (id, (dir, res)) in discovered {
            match res {
                Ok(loaded) => {
                    let settings = load_plugin_settings(&loaded.manifest);
                    let entry = map.entry(id.clone()).or_insert_with(|| ManagedPlugin {
                        id: id.clone(),
                        dir: dir.clone(),
                        loaded: Some(loaded.clone()),
                        status: PluginStatus::Disabled,
                        process: None,
                        last_poll: None,
                        consecutive_failures: 0,
                        settings: settings.clone(),
                        latest_metrics: Vec::new(),
                        latest_cards: Vec::new(),
                        card_histories: BTreeMap::new(),
                        card_feedback: BTreeMap::new(),
                        notify_timestamps: VecDeque::new(),
                    });
                    entry.dir = dir;
                    entry.loaded = Some(loaded);
                    entry.settings = settings;
                }
                Err(err) => {
                    let entry = map.entry(id.clone()).or_insert_with(|| ManagedPlugin {
                        id: id.clone(),
                        dir: dir.clone(),
                        loaded: None,
                        status: PluginStatus::Invalid(err.clone()),
                        process: None,
                        last_poll: None,
                        consecutive_failures: 0,
                        settings: BTreeMap::new(),
                        latest_metrics: Vec::new(),
                        latest_cards: Vec::new(),
                        card_histories: BTreeMap::new(),
                        card_feedback: BTreeMap::new(),
                        notify_timestamps: VecDeque::new(),
                    });
                    entry.dir = dir;
                    entry.loaded = None;
                    entry.process = None;
                    entry.latest_metrics.clear();
                    entry.latest_cards.clear();
                    entry.status = PluginStatus::Invalid(err);
                }
            }
        }

        drop(map);
        self.sync_with_config(config);
    }

    /// Reconciles enabled/permission states from `AppConfig` (stops disabled or unapproved plugins).
    pub fn sync_with_config(&self, config: &AppConfig) {
        let mut map = self.inner.lock();
        for entry in map.values_mut() {
            let Some(loaded) = entry.loaded.as_ref() else {
                entry.process = None;
                continue;
            };
            let user_rec = config.plugins.get(&entry.id);
            let enabled = user_rec.map(|r| r.enabled).unwrap_or(false);
            let granted: BTreeSet<PluginPermission> = user_rec
                .map(|r| r.granted_permissions.iter().copied().collect())
                .unwrap_or_default();
            let required = loaded.manifest.normalized_permissions();
            let missing: Vec<PluginPermission> = required.difference(&granted).copied().collect();

            if !enabled {
                entry.process = None;
                entry.latest_metrics.clear();
                entry.latest_cards.clear();
                entry.consecutive_failures = 0;
                entry.status = PluginStatus::Disabled;
            } else if !missing.is_empty() {
                // Security invariant: never run if manifest declares any unapproved permission.
                entry.process = None;
                entry.latest_metrics.clear();
                entry.latest_cards.clear();
                entry.status = PluginStatus::NeedsApproval { missing };
            } else if matches!(
                entry.status,
                PluginStatus::Disabled | PluginStatus::NeedsApproval { .. }
            ) {
                entry.consecutive_failures = 0;
                entry.status = PluginStatus::Running;
            }
        }
        self.rebuild_snapshot_locked(&map, config);
    }

    /// Resets a faulted plugin so it will be spawned again on the next poll cycle.
    pub fn retry_plugin(&self, plugin_id: &str, config: &AppConfig) {
        let mut map = self.inner.lock();
        if let Some(entry) = map.get_mut(plugin_id) {
            entry.process = None;
            entry.consecutive_failures = 0;
            entry.last_poll = None;
            if matches!(entry.status, PluginStatus::Faulted(_)) {
                entry.status = PluginStatus::Running;
            }
        }
        self.rebuild_snapshot_locked(&map, config);
    }

    /// Called by the background collector thread. Zero overhead when no plugins are enabled.
    /// Returns `true` if any plugin state or output changed.
    pub fn poll_due_plugins(&self, config: &AppConfig, host_snap: &MetricsSnapshot) -> bool {
        let mut map = self.inner.lock();
        if map.is_empty() {
            return false;
        }

        let now = Instant::now();
        let mut changed = false;

        for entry in map.values_mut() {
            if entry.status != PluginStatus::Running {
                continue;
            }
            let Some(loaded) = entry.loaded.clone() else {
                continue;
            };

            let interval = Duration::from_millis(loaded.manifest.effective_interval_ms());
            if let Some(last) = entry.last_poll
                && now.duration_since(last) < interval
            {
                continue;
            }
            entry.last_poll = Some(now);

            let user_rec = config.plugins.get(&entry.id);
            let granted: BTreeSet<PluginPermission> = user_rec
                .map(|r| r.granted_permissions.iter().copied().collect())
                .unwrap_or_default();
            let required = loaded.manifest.normalized_permissions();
            let missing: Vec<PluginPermission> = required.difference(&granted).copied().collect();
            if !missing.is_empty() {
                entry.process = None;
                entry.status = PluginStatus::NeedsApproval { missing };
                changed = true;
                continue;
            }

            // Lazy-spawn sandboxed process on first due poll.
            if entry.process.is_none() {
                let data_dir = AppConfig::plugin_data_dir(&entry.id);
                if granted.contains(&PluginPermission::FilesystemPluginData) {
                    let _ = fs::create_dir_all(&data_dir);
                }
                match SandboxedPluginProcess::spawn(&loaded, &granted, &data_dir) {
                    Ok(proc) => entry.process = Some(proc),
                    Err(err) => {
                        entry.consecutive_failures += 1;
                        if entry.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                            entry.status = PluginStatus::Faulted(err);
                            changed = true;
                        }
                        continue;
                    }
                }
            }

            let req = PluginRequest::Poll {
                config: toml_map_to_json(&entry.settings),
                host_metrics: if granted.contains(&PluginPermission::ReadHostMetrics) {
                    Some(HostMetricsView::from(host_snap))
                } else {
                    None
                },
            };

            let poll_res = entry.process.as_mut().unwrap().poll(&req);
            match poll_res {
                Ok(resp) => {
                    entry.consecutive_failures = 0;
                    for card in &resp.cards {
                        if let Some(val) = card.sparkline_value {
                            entry
                                .card_histories
                                .entry(card.id.clone())
                                .or_default()
                                .push(val);
                        }
                    }
                    if granted.contains(&PluginPermission::Notifications) {
                        for notif in &resp.notifications {
                            emit_plugin_notification(
                                &loaded.manifest.name,
                                notif,
                                &mut entry.notify_timestamps,
                            );
                        }
                    }
                    entry.latest_metrics = resp.metrics;
                    entry.latest_cards = resp.cards;
                    changed = true;
                }
                Err(err) => {
                    // Kill & drop broken process so next attempt starts clean.
                    entry.process = None;
                    entry.consecutive_failures += 1;
                    if entry.consecutive_failures >= MAX_CONSECUTIVE_FAILURES {
                        entry.latest_metrics.clear();
                        entry.latest_cards.clear();
                        entry.status = PluginStatus::Faulted(err);
                    }
                    changed = true;
                }
            }
        }

        if changed {
            self.rebuild_snapshot_locked(&map, config);
        }
        changed
    }

    /// Dispatches a user-clicked popover card action to the sandboxed plugin process.
    /// Runs synchronously; callers should invoke it off the UI thread.
    pub fn dispatch_card_action(
        &self,
        plugin_id: &str,
        card_id: &str,
        action_id: &str,
        config: &AppConfig,
        host_snap: &MetricsSnapshot,
    ) -> bool {
        let mut need_refresh = false;
        {
            let mut map = self.inner.lock();
            let Some(entry) = map.get_mut(plugin_id) else {
                return false;
            };
            if entry.status != PluginStatus::Running {
                return false;
            }
            let Some(loaded) = entry.loaded.clone() else {
                return false;
            };
            let user_rec = config.plugins.get(plugin_id);
            let granted: BTreeSet<PluginPermission> = user_rec
                .map(|r| r.granted_permissions.iter().copied().collect())
                .unwrap_or_default();
            if !granted.contains(&PluginPermission::PopoverCards) {
                return false;
            }
            let Some(proc) = entry.process.as_mut() else {
                return false;
            };

            let req = PluginRequest::Action {
                card_id: card_id.to_string(),
                action_id: action_id.to_string(),
                config: toml_map_to_json(&entry.settings),
            };

            match proc.invoke_action(&req) {
                Ok(resp) => {
                    if let Some(text) = resp.copy_text
                        && granted.contains(&PluginPermission::ClipboardWrite)
                    {
                        let _ = write_clipboard_text(&text);
                    }
                    if let Some(notif) = resp.notify
                        && granted.contains(&PluginPermission::Notifications)
                    {
                        emit_plugin_notification(
                            &loaded.manifest.name,
                            &notif,
                            &mut entry.notify_timestamps,
                        );
                    }
                    if let Some(msg) = resp.message {
                        entry
                            .card_feedback
                            .insert(card_id.to_string(), (msg, Instant::now()));
                    }
                    if resp.refresh_now {
                        entry.last_poll = None;
                        need_refresh = true;
                    }
                }
                Err(err) => {
                    entry.card_feedback.insert(
                        card_id.to_string(),
                        (err.chars().take(40).collect(), Instant::now()),
                    );
                }
            }
            self.rebuild_snapshot_locked(&map, config);
        }

        if need_refresh {
            let _ = self.poll_due_plugins(config, host_snap);
        }
        true
    }

    pub fn shutdown_all(&self) {
        let mut map = self.inner.lock();
        for entry in map.values_mut() {
            entry.process = None;
        }
    }

    fn rebuild_snapshot_locked(&self, map: &BTreeMap<String, ManagedPlugin>, config: &AppConfig) {
        let mut summaries = Vec::with_capacity(map.len());
        let mut active_bar_metrics = Vec::new();
        let mut active_popover_cards = Vec::new();

        for entry in map.values() {
            let user_rec = config.plugins.get(&entry.id);
            let enabled = user_rec.map(|r| r.enabled).unwrap_or(false);
            let granted: BTreeSet<PluginPermission> = user_rec
                .map(|r| r.granted_permissions.iter().copied().collect())
                .unwrap_or_default();
            let disabled_bar: BTreeSet<String> = user_rec
                .map(|r| r.disabled_bar_metrics.iter().cloned().collect())
                .unwrap_or_default();

            let manifest_opt = entry.loaded.as_ref().map(|l| l.manifest.clone());
            let has_settings_window = manifest_opt
                .as_ref()
                .map(|m| {
                    m.has_permission(PluginPermission::CustomSettingsWindow)
                        && !m.settings_schema.is_empty()
                })
                .unwrap_or(false);

            if entry.status == PluginStatus::Running {
                let plugin_name = manifest_opt
                    .as_ref()
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| entry.id.clone());

                if granted.contains(&PluginPermission::BarMetrics) {
                    for m in &entry.latest_metrics {
                        if !disabled_bar.contains(&m.id) {
                            active_bar_metrics.push(ResolvedBarMetric {
                                plugin_id: entry.id.clone(),
                                plugin_name: plugin_name.clone(),
                                metric: m.clone(),
                            });
                        }
                    }
                }

                if granted.contains(&PluginPermission::PopoverCards) {
                    let now = Instant::now();
                    for c in &entry.latest_cards {
                        let history = entry.card_histories.get(&c.id).cloned().unwrap_or_default();
                        let feedback = entry
                            .card_feedback
                            .get(&c.id)
                            .filter(|(_, ts)| now.duration_since(*ts) <= CARD_FEEDBACK_TTL)
                            .map(|(msg, _)| msg.clone());
                        active_popover_cards.push(ResolvedPopoverCard {
                            plugin_id: entry.id.clone(),
                            plugin_name: plugin_name.clone(),
                            card: c.clone(),
                            history,
                            feedback,
                        });
                    }
                }
            }

            summaries.push(PluginSummary {
                id: entry.id.clone(),
                manifest: manifest_opt,
                dir: entry.dir.clone(),
                status: entry.status.clone(),
                enabled,
                granted_permissions: granted,
                disabled_bar_metrics: disabled_bar,
                has_settings_window,
                latest_metrics: entry.latest_metrics.clone(),
                latest_cards: entry.latest_cards.clone(),
            });
        }

        let mut snap = self.snapshot.write();
        snap.seq = snap.seq.wrapping_add(1);
        snap.summaries = summaries;
        snap.active_bar_metrics = active_bar_metrics;
        snap.active_popover_cards = active_popover_cards;
    }
}

fn load_plugin_settings(manifest: &PluginManifest) -> BTreeMap<String, toml::Value> {
    let mut settings = BTreeMap::new();
    for field in &manifest.settings_schema {
        let default_val = match field.kind {
            SettingFieldKind::Toggle => match field.default.as_ref() {
                Some(toml::Value::Boolean(b)) => toml::Value::Boolean(*b),
                _ => toml::Value::Boolean(false),
            },
            SettingFieldKind::Number => match field.default.as_ref() {
                Some(toml::Value::Float(f)) => toml::Value::Float(*f),
                Some(toml::Value::Integer(i)) => toml::Value::Float(*i as f64),
                _ => toml::Value::Float(field.min.unwrap_or(0.0)),
            },
            SettingFieldKind::Select => match field.default.as_ref() {
                Some(toml::Value::String(s)) => toml::Value::String(s.clone()),
                _ => toml::Value::String(field.options.first().cloned().unwrap_or_default()),
            },
            SettingFieldKind::Text => match field.default.as_ref() {
                Some(toml::Value::String(s)) => toml::Value::String(s.clone()),
                _ => toml::Value::String(String::new()),
            },
        };
        settings.insert(field.key.clone(), default_val);
    }

    let cfg_path = AppConfig::plugin_data_dir(&manifest.id).join("config.toml");
    if let Ok(raw) = fs::read_to_string(cfg_path)
        && let Ok(toml::Value::Table(tbl)) = toml::from_str::<toml::Value>(&raw)
    {
        for (k, v) in tbl {
            if settings.contains_key(&k) {
                settings.insert(k, v);
            }
        }
    }
    settings
}

fn toml_map_to_json(map: &BTreeMap<String, toml::Value>) -> BTreeMap<String, serde_json::Value> {
    map.iter()
        .map(|(k, v)| (k.clone(), toml_to_json_value(v)))
        .collect()
}

fn toml_to_json_value(v: &toml::Value) -> serde_json::Value {
    match v {
        toml::Value::String(s) => serde_json::Value::String(s.clone()),
        toml::Value::Integer(i) => serde_json::Value::from(*i),
        toml::Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        toml::Value::Boolean(b) => serde_json::Value::Bool(*b),
        toml::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(toml_to_json_value).collect())
        }
        toml::Value::Table(tbl) => serde_json::Value::Object(
            tbl.iter()
                .map(|(k, val)| (k.clone(), toml_to_json_value(val)))
                .collect(),
        ),
        toml::Value::Datetime(dt) => serde_json::Value::String(dt.to_string()),
    }
}

/// Opens the plugins directory in Windows Explorer (non-elevated if possible, fallback shell).
pub fn open_plugins_folder() {
    let dir = AppConfig::plugins_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = std::process::Command::new("explorer.exe").arg(&dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_rate_limiter_enforces_cooldown_and_window() {
        let mut ts = VecDeque::new();
        let t0 = Instant::now();
        assert!(check_and_record_notify_rate(&mut ts, t0));
        // Within 10s cooldown -> blocked
        assert!(!check_and_record_notify_rate(
            &mut ts,
            t0 + Duration::from_secs(5)
        ));
        // After 10s -> allowed (2nd)
        assert!(check_and_record_notify_rate(
            &mut ts,
            t0 + Duration::from_secs(11)
        ));
        // After another 10s -> allowed (3rd)
        assert!(check_and_record_notify_rate(
            &mut ts,
            t0 + Duration::from_secs(22)
        ));
        // 4th within 60s window -> blocked
        assert!(!check_and_record_notify_rate(
            &mut ts,
            t0 + Duration::from_secs(35)
        ));
        // After first timestamp expires (>60s) -> allowed again
        assert!(check_and_record_notify_rate(
            &mut ts,
            t0 + Duration::from_secs(62)
        ));
    }

    fn compile_mock_plugin(dir: &std::path::Path, exe_name: &str, source: &str) -> PathBuf {
        let src_path = dir.join("mock_src.rs");
        let exe_path = dir.join(exe_name);
        fs::write(&src_path, source).expect("write mock plugin source");
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let status = std::process::Command::new(rustc)
            .arg(&src_path)
            .arg("-o")
            .arg(&exe_path)
            .status()
            .expect("invoke rustc for mock plugin");
        assert!(status.success(), "rustc failed to compile mock plugin");
        let _ = fs::remove_file(&src_path);
        exe_path
    }

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "hachimi_e2e_{label}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    const MOCK_ECHO_PLUGIN_SRC: &str = r##"
use std::io::{self, BufRead, Write};
fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines().flatten() {
        if line.contains("\"type\":\"poll\"") {
            let _ = writeln!(stdout, "{}", r#"{"metrics":[{"id":"m1","label":"MK","display_name":"Mock","value":"42W","heat":0.5}],"cards":[{"id":"c1","title":"Mock Card","headline":"42W","meta":"ok","progress":0.42,"heat":0.5,"sparkline_value":42.0,"actions":[{"id":"ping","label":"Ping"}]}],"notifications":[{"title":"Hi","body":"Test","level":"info"}]}"#);
            let _ = stdout.flush();
        } else if line.contains("\"type\":\"action\"") {
            let _ = writeln!(stdout, "{}", r#"{"message":"Pong!","copy_text":null,"refresh_now":true,"notify":null}"#);
            let _ = stdout.flush();
        }
    }
}
"##;

    const MOCK_CRASH_PLUGIN_SRC: &str = r#"
fn main() {
    std::process::exit(1);
}
"#;

    #[test]
    fn e2e_sandboxed_plugin_lifecycle_and_action() {
        let root = unique_temp_dir("lifecycle");
        let plugin_dir = root.join("mock-ok");
        fs::create_dir_all(&plugin_dir).unwrap();
        compile_mock_plugin(&plugin_dir, "mock.exe", MOCK_ECHO_PLUGIN_SRC);
        fs::write(
            plugin_dir.join("plugin.toml"),
            r#"
id = "mock-ok"
name = "Mock OK"
version = "0.1.0"
entry = "mock.exe"
min_interval_ms = 500
permissions = ["bar_metrics", "popover_cards"]
"#,
        )
        .unwrap();

        let mut cfg = AppConfig::default();
        let host = PluginHost::new_in_dir(root.clone(), &cfg);

        // 1. Default-deny: newly discovered plugin is Disabled
        let snap0 = host.ui_snapshot();
        assert_eq!(snap0.summaries.len(), 1);
        assert_eq!(snap0.summaries[0].status, PluginStatus::Disabled);

        // 2. Enabled without granting permissions -> NeedsApproval
        cfg.plugins.insert(
            "mock-ok".into(),
            crate::config::PluginUserRecord {
                enabled: true,
                granted_permissions: Vec::new(),
                disabled_bar_metrics: Vec::new(),
            },
        );
        host.sync_with_config(&cfg);
        assert!(matches!(
            host.ui_snapshot().summaries[0].status,
            PluginStatus::NeedsApproval { .. }
        ));

        // 3. Grant declared permissions -> spawns in sandbox and returns metrics + card
        cfg.plugins.get_mut("mock-ok").unwrap().granted_permissions =
            vec![PluginPermission::BarMetrics, PluginPermission::PopoverCards];
        host.sync_with_config(&cfg);
        let changed = host.poll_due_plugins(&cfg, &MetricsSnapshot::default());
        assert!(changed);

        let snap1 = host.ui_snapshot();
        assert_eq!(snap1.summaries[0].status, PluginStatus::Running);
        assert_eq!(snap1.active_bar_metrics.len(), 1);
        assert_eq!(snap1.active_bar_metrics[0].metric.value, "42W");
        assert_eq!(snap1.active_popover_cards.len(), 1);
        assert_eq!(snap1.active_popover_cards[0].card.title, "Mock Card");

        // 4. Dispatch card action -> feedback stored on card snapshot
        let act_changed =
            host.dispatch_card_action("mock-ok", "c1", "ping", &cfg, &MetricsSnapshot::default());
        assert!(act_changed);
        let snap2 = host.ui_snapshot();
        assert_eq!(
            snap2.active_popover_cards[0].feedback.as_deref(),
            Some("Pong!")
        );

        host.shutdown_all();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn e2e_sandboxed_plugin_strips_ungranted_outputs() {
        let root = unique_temp_dir("perms");
        let plugin_dir = root.join("mock-bar-only");
        fs::create_dir_all(&plugin_dir).unwrap();
        compile_mock_plugin(&plugin_dir, "mock.exe", MOCK_ECHO_PLUGIN_SRC);
        // Declares ONLY bar_metrics, even though binary emits cards & notifications
        fs::write(
            plugin_dir.join("plugin.toml"),
            r#"
id = "mock-bar-only"
name = "Bar Only"
version = "0.1.0"
entry = "mock.exe"
min_interval_ms = 500
permissions = ["bar_metrics"]
"#,
        )
        .unwrap();

        let mut cfg = AppConfig::default();
        cfg.plugins.insert(
            "mock-bar-only".into(),
            crate::config::PluginUserRecord {
                enabled: true,
                granted_permissions: vec![PluginPermission::BarMetrics],
                disabled_bar_metrics: Vec::new(),
            },
        );
        let host = PluginHost::new_in_dir(root.clone(), &cfg);
        host.poll_due_plugins(&cfg, &MetricsSnapshot::default());

        let snap = host.ui_snapshot();
        assert_eq!(snap.active_bar_metrics.len(), 1);
        assert!(
            snap.active_popover_cards.is_empty(),
            "cards must be stripped without popover_cards permission"
        );

        host.shutdown_all();
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn e2e_sandboxed_plugin_circuit_breaker_on_crash() {
        let root = unique_temp_dir("crash");
        let plugin_dir = root.join("mock-crash");
        fs::create_dir_all(&plugin_dir).unwrap();
        compile_mock_plugin(&plugin_dir, "crash.exe", MOCK_CRASH_PLUGIN_SRC);
        fs::write(
            plugin_dir.join("plugin.toml"),
            r#"
id = "mock-crash"
name = "Mock Crash"
version = "0.1.0"
entry = "crash.exe"
min_interval_ms = 500
permissions = ["bar_metrics"]
"#,
        )
        .unwrap();

        let mut cfg = AppConfig::default();
        cfg.plugins.insert(
            "mock-crash".into(),
            crate::config::PluginUserRecord {
                enabled: true,
                granted_permissions: vec![PluginPermission::BarMetrics],
                disabled_bar_metrics: Vec::new(),
            },
        );
        let host = PluginHost::new_in_dir(root.clone(), &cfg);

        for _ in 0..MAX_CONSECUTIVE_FAILURES {
            host.poll_due_plugins(&cfg, &MetricsSnapshot::default());
            std::thread::sleep(Duration::from_millis(550));
        }

        let snap = host.ui_snapshot();
        assert!(
            matches!(snap.summaries[0].status, PluginStatus::Faulted(_)),
            "expected Faulted after 3 consecutive crashes, got {:?}",
            snap.summaries[0].status
        );

        host.shutdown_all();
        let _ = fs::remove_dir_all(&root);
    }
}
