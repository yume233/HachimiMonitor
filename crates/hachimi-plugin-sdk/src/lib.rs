use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

/// Current NDJSON plugin protocol version.
pub const PROTOCOL_VERSION: u32 = 1;

/// Hard protocol caps enforced by the host to protect UI layout and memory.
pub const MAX_BAR_METRICS_PER_PLUGIN: usize = 6;
pub const MAX_POPOVER_CARDS_PER_PLUGIN: usize = 4;
pub const MAX_ACTIONS_PER_CARD: usize = 3;
pub const MAX_RESPONSE_LINE_BYTES: usize = 64 * 1024;

/// Read-only hardware telemetry snapshot forwarded by the host when a plugin
/// has been granted the `read_host_metrics` permission.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostMetricsView {
    #[serde(default)]
    pub cpu_usage_pct: f32,
    #[serde(default)]
    pub cpu_freq_ghz: Option<f32>,
    #[serde(default)]
    pub cpu_temp_c: Option<f32>,
    #[serde(default)]
    pub cpu_power_w: Option<f32>,
    #[serde(default)]
    pub ram_usage_pct: f32,
    #[serde(default)]
    pub ram_used_gb: f32,
    #[serde(default)]
    pub ram_total_gb: f32,
    #[serde(default)]
    pub gpu_usage_pct: Option<f32>,
    #[serde(default)]
    pub gpu_temp_c: Option<f32>,
    #[serde(default)]
    pub gpu_power_w: Option<f32>,
    #[serde(default)]
    pub net_up_bps: f64,
    #[serde(default)]
    pub net_down_bps: f64,
    #[serde(default)]
    pub disk_read_bps: f64,
    #[serde(default)]
    pub disk_write_bps: f64,
}

/// NDJSON request sent from the HachimiMonitor host to a plugin over stdin.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PluginRequest {
    Poll {
        #[serde(default)]
        config: BTreeMap<String, serde_json::Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host_metrics: Option<HostMetricsView>,
    },
    ConfigChanged {
        #[serde(default)]
        config: BTreeMap<String, serde_json::Value>,
    },
    Action {
        card_id: String,
        action_id: String,
        #[serde(default)]
        config: BTreeMap<String, serde_json::Value>,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginNotifyLevel {
    #[default]
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginNotification {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub level: PluginNotifyLevel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginCardAction {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginBarMetric {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub display_name: String,
    pub value: String,
    /// Normalized thermal/load intensity in `0.0..=1.0` for White -> Yellow -> Red ramp.
    #[serde(default)]
    pub heat: f32,
    /// Optional 0.0..=1.0 ratio used by the host's taskbar progress-fill mode.
    /// Leave `None` for non-percentage metrics (temperature, speed, wattage, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginPopoverCard {
    pub id: String,
    pub title: String,
    pub headline: String,
    #[serde(default)]
    pub meta: String,
    /// Optional 0.0..=1.0 progress bar ratio.
    #[serde(default)]
    pub progress: Option<f32>,
    /// Normalized 0.0..=1.0 color heat ratio for headline.
    #[serde(default)]
    pub heat: f32,
    /// Optional numeric sample appended to the host-maintained 32-bar sparkline.
    #[serde(default)]
    pub sparkline_value: Option<f32>,
    /// Optional interactive buttons rendered at the bottom of the card (max 3).
    #[serde(default)]
    pub actions: Vec<PluginCardAction>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginPollResponse {
    #[serde(default)]
    pub metrics: Vec<PluginBarMetric>,
    #[serde(default)]
    pub cards: Vec<PluginPopoverCard>,
    #[serde(default)]
    pub notifications: Vec<PluginNotification>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PluginActionResponse {
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub copy_text: Option<String>,
    #[serde(default)]
    pub refresh_now: bool,
    #[serde(default)]
    pub notify: Option<PluginNotification>,
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.trim().chars().take(max_chars).collect()
}

fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn sanitize_notification(mut n: PluginNotification) -> Option<PluginNotification> {
    n.title = truncate_chars(&n.title, 48);
    n.body = truncate_chars(&n.body, 180);
    if n.title.is_empty() && n.body.is_empty() {
        return None;
    }
    Some(n)
}

impl PluginPollResponse {
    /// Enforces host security and UI bounds on untrusted plugin output.
    pub fn sanitize(
        mut self,
        allow_bar: bool,
        allow_cards: bool,
        allow_notifications: bool,
    ) -> Self {
        if allow_bar {
            self.metrics.truncate(MAX_BAR_METRICS_PER_PLUGIN);
            for m in &mut self.metrics {
                m.id = truncate_chars(&m.id, 32);
                m.label = truncate_chars(&m.label, 8);
                m.display_name = truncate_chars(&m.display_name, 32);
                m.value = truncate_chars(&m.value, 16);
                m.heat = sanitize_unit(m.heat);
                m.progress = m.progress.map(sanitize_unit);
            }
            self.metrics
                .retain(|m| !m.id.is_empty() && !m.label.is_empty());
        } else {
            self.metrics.clear();
        }

        if allow_cards {
            self.cards.truncate(MAX_POPOVER_CARDS_PER_PLUGIN);
            for c in &mut self.cards {
                c.id = truncate_chars(&c.id, 32);
                c.title = truncate_chars(&c.title, 28);
                c.headline = truncate_chars(&c.headline, 24);
                c.meta = truncate_chars(&c.meta, 64);
                c.heat = sanitize_unit(c.heat);
                c.progress = c.progress.map(sanitize_unit);
                c.sparkline_value = c
                    .sparkline_value
                    .filter(|v| v.is_finite())
                    .map(|v| v.max(0.0));
                c.actions.truncate(MAX_ACTIONS_PER_CARD);
                for a in &mut c.actions {
                    a.id = truncate_chars(&a.id, 32);
                    a.label = truncate_chars(&a.label, 12);
                }
                c.actions
                    .retain(|a| !a.id.is_empty() && !a.label.is_empty());
            }
            self.cards
                .retain(|c| !c.id.is_empty() && !c.title.is_empty());
        } else {
            self.cards.clear();
        }

        if allow_notifications {
            self.notifications = self
                .notifications
                .into_iter()
                .filter_map(sanitize_notification)
                .take(1)
                .collect();
        } else {
            self.notifications.clear();
        }

        self
    }
}

impl PluginActionResponse {
    pub fn sanitize(mut self, allow_clipboard: bool, allow_notifications: bool) -> Self {
        self.message = self
            .message
            .map(|m| truncate_chars(&m, 48))
            .filter(|m| !m.is_empty());
        if allow_clipboard {
            self.copy_text = self
                .copy_text
                .map(|t| t.chars().take(2048).collect::<String>())
                .filter(|t| !t.is_empty());
        } else {
            self.copy_text = None;
        }
        if allow_notifications {
            self.notify = self.notify.and_then(sanitize_notification);
        } else {
            self.notify = None;
        }
        self
    }
}

/// Trait implemented by Rust plugins using the stdio NDJSON loop.
pub trait PluginHandler {
    fn on_config_changed(&mut self, _config: &BTreeMap<String, serde_json::Value>) {}

    fn poll(
        &mut self,
        config: &BTreeMap<String, serde_json::Value>,
        host_metrics: Option<&HostMetricsView>,
    ) -> PluginPollResponse;

    fn on_action(
        &mut self,
        _card_id: &str,
        _action_id: &str,
        _config: &BTreeMap<String, serde_json::Value>,
    ) -> PluginActionResponse {
        PluginActionResponse::default()
    }
}

/// Runs a blocking NDJSON stdio loop for a HachimiMonitor plugin.
pub fn run_stdio_plugin<H: PluginHandler>(mut handler: H) {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line_res in stdin.lock().lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<PluginRequest>(trimmed) else {
            continue;
        };

        match req {
            PluginRequest::ConfigChanged { config } => {
                handler.on_config_changed(&config);
            }
            PluginRequest::Poll {
                config,
                host_metrics,
            } => {
                let resp = handler.poll(&config, host_metrics.as_ref());
                if let Ok(out) = serde_json::to_string(&resp) {
                    let _ = writeln!(stdout, "{out}");
                    let _ = stdout.flush();
                }
            }
            PluginRequest::Action {
                card_id,
                action_id,
                config,
            } => {
                let resp = handler.on_action(&card_id, &action_id, &config);
                if let Ok(out) = serde_json::to_string(&resp) {
                    let _ = writeln!(stdout, "{out}");
                    let _ = stdout.flush();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_enforces_permissions_and_bounds() {
        let resp = PluginPollResponse {
            metrics: vec![PluginBarMetric {
                id: "m1".into(),
                label: "VERYLONGLABEL".into(),
                display_name: "Test".into(),
                value: "12345678901234567890".into(),
                heat: f32::NAN,
                progress: Some(1.75),
            }],
            cards: vec![PluginPopoverCard {
                id: "c1".into(),
                title: "Card".into(),
                headline: "99%".into(),
                meta: "ok".into(),
                progress: Some(2.5),
                heat: -1.0,
                sparkline_value: Some(f32::INFINITY),
                actions: vec![
                    PluginCardAction {
                        id: "refresh".into(),
                        label: "Refresh".into(),
                    },
                    PluginCardAction {
                        id: "a2".into(),
                        label: "A2".into(),
                    },
                    PluginCardAction {
                        id: "a3".into(),
                        label: "A3".into(),
                    },
                    PluginCardAction {
                        id: "a4".into(),
                        label: "Dropped".into(),
                    },
                ],
            }],
            notifications: vec![PluginNotification {
                title: "Alert".into(),
                body: "High temp".into(),
                level: PluginNotifyLevel::Warn,
            }],
        };

        let blocked = resp.clone().sanitize(false, false, false);
        assert!(blocked.metrics.is_empty());
        assert!(blocked.cards.is_empty());
        assert!(blocked.notifications.is_empty());

        let allowed = resp.sanitize(true, true, true);
        assert_eq!(allowed.metrics[0].label.chars().count(), 8);
        assert_eq!(allowed.metrics[0].value.chars().count(), 16);
        assert_eq!(allowed.metrics[0].heat, 0.0);
        assert_eq!(allowed.metrics[0].progress, Some(1.0));
        assert_eq!(allowed.cards[0].progress, Some(1.0));
        assert_eq!(allowed.cards[0].heat, 0.0);
        assert_eq!(allowed.cards[0].sparkline_value, None);
        assert_eq!(allowed.cards[0].actions.len(), MAX_ACTIONS_PER_CARD);
        assert_eq!(allowed.notifications.len(), 1);
    }

    #[test]
    fn request_roundtrip_serde() {
        let req = PluginRequest::Poll {
            config: BTreeMap::new(),
            host_metrics: Some(HostMetricsView {
                cpu_power_w: Some(42.5),
                ..Default::default()
            }),
        };
        let line = serde_json::to_string(&req).unwrap();
        let parsed: PluginRequest = serde_json::from_str(&line).unwrap();
        match parsed {
            PluginRequest::Poll { host_metrics, .. } => {
                assert_eq!(host_metrics.unwrap().cpu_power_w, Some(42.5));
            }
            _ => panic!("unexpected variant"),
        }
    }
}
