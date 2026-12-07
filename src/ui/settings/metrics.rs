use super::{SettingsView, seg_btn};
use crate::config::{AppConfig, MetricKind};
use crate::plugins::PluginStatus;
use crate::plugins::manifest::PluginPermission;
use crate::ui::theme::Palette;
use gpui::{Context, Div, MouseButton, div, prelude::*, px};
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

struct PluginMetricRowInfo {
    plugin_id: String,
    plugin_name: String,
    metric_id: String,
    label: String,
    display_name: String,
    enabled: bool,
}

enum MetricRow {
    Builtin { kind: MetricKind, enabled: bool },
    Plugin(PluginMetricRowInfo),
}

impl SettingsView {
    pub(super) fn render_metrics(
        &self,
        cfg: &AppConfig,
        lang: &str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let plug_snap = self.plugin_host.ui_snapshot();
        let mut plugin_rows: BTreeMap<String, PluginMetricRowInfo> = BTreeMap::new();
        let mut plugin_keys: Vec<String> = Vec::new();

        for p in &plug_snap.summaries {
            let is_active = p.enabled && matches!(p.status, PluginStatus::Running);
            let has_bar_perm = p
                .granted_permissions
                .contains(&PluginPermission::BarMetrics);
            if !is_active || !has_bar_perm {
                continue;
            }
            let plugin_name = p
                .manifest
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| p.id.clone());

            if let Some(m) = &p.manifest {
                for dm in &m.bar_metrics {
                    let key = AppConfig::plugin_metric_key(&p.id, &dm.id);
                    if let Entry::Vacant(slot) = plugin_rows.entry(key.clone()) {
                        let enabled = cfg.is_plugin_metric_enabled(&p.id, &dm.id);
                        plugin_keys.push(key);
                        slot.insert(PluginMetricRowInfo {
                            plugin_id: p.id.clone(),
                            plugin_name: plugin_name.clone(),
                            metric_id: dm.id.clone(),
                            label: dm.label.clone(),
                            display_name: if dm.display_name.is_empty() {
                                dm.label.clone()
                            } else {
                                dm.display_name.clone()
                            },
                            enabled,
                        });
                    }
                }
            }
            for lm in &p.latest_metrics {
                let key = AppConfig::plugin_metric_key(&p.id, &lm.id);
                if let Entry::Vacant(slot) = plugin_rows.entry(key.clone()) {
                    let enabled = cfg.is_plugin_metric_enabled(&p.id, &lm.id);
                    plugin_keys.push(key);
                    slot.insert(PluginMetricRowInfo {
                        plugin_id: p.id.clone(),
                        plugin_name: plugin_name.clone(),
                        metric_id: lm.id.clone(),
                        label: lm.label.clone(),
                        display_name: if lm.display_name.is_empty() {
                            lm.label.clone()
                        } else {
                            lm.display_name.clone()
                        },
                        enabled,
                    });
                }
            }
        }

        let resolved_order = cfg.resolved_metric_order(&plugin_keys);
        let mut rows: Vec<(String, MetricRow)> = Vec::with_capacity(resolved_order.len());
        for key in &resolved_order {
            if let Some(item) = cfg.metrics.iter().find(|m| m.kind.order_key() == *key) {
                rows.push((
                    key.clone(),
                    MetricRow::Builtin {
                        kind: item.kind,
                        enabled: item.enabled,
                    },
                ));
            } else if let Some(info) = plugin_rows.remove(key) {
                rows.push((key.clone(), MetricRow::Plugin(info)));
            }
        }

        let order_keys: Vec<String> = rows.iter().map(|(k, _)| k.clone()).collect();
        let total = rows.len();
        let mut list = div().flex().flex_col().gap(px(6.0));

        for (idx, (_key, row)) in rows.into_iter().enumerate() {
            let hover_bg = palette.panel_card_hover;
            let hover_bd = palette.panel_border_hover;

            let (enabled, display_name, short_label, plugin_badge, toggle_el) = match row {
                MetricRow::Builtin { kind, enabled } => (
                    enabled,
                    kind.display_name(lang),
                    kind.short_label().to_string(),
                    None,
                    div().id(("metric-toggle", idx)).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.mutate_config(cx, |c| c.toggle_metric(kind));
                        }),
                    ),
                ),
                MetricRow::Plugin(info) => {
                    let pid = info.plugin_id.clone();
                    let mid = info.metric_id.clone();
                    (
                        info.enabled,
                        info.display_name,
                        info.label,
                        Some(info.plugin_name),
                        div().id(("metric-toggle", idx)).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.mutate_config(cx, |c| c.toggle_plugin_metric(&pid, &mid));
                            }),
                        ),
                    )
                }
            };

            let order_up = order_keys.clone();
            let order_down = order_keys.clone();

            list = list.child(
                div()
                    .w_full()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(9.0))
                    .bg(palette.panel_card)
                    .border_1()
                    .border_color(palette.panel_border)
                    .hover(move |s| s.bg(hover_bg).border_color(hover_bd))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        toggle_el
                            .flex_1()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .child(
                                div()
                                    .w(px(17.0))
                                    .h(px(17.0))
                                    .rounded(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(if enabled {
                                        palette.accent_bg
                                    } else {
                                        palette.panel_bg
                                    })
                                    .border_1()
                                    .border_color(if enabled {
                                        palette.accent_bg
                                    } else {
                                        palette.panel_border_hover
                                    })
                                    .text_size(px(11.0))
                                    .text_color(palette.accent_text)
                                    .child(if enabled { "✓" } else { "" }),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(palette.panel_text)
                                    .child(display_name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_family(cfg.font_family.clone())
                                    .text_color(palette.panel_muted)
                                    .child(short_label),
                            )
                            .children(plugin_badge.map(|pname| {
                                div()
                                    .px(px(6.0))
                                    .py(px(1.5))
                                    .rounded(px(5.0))
                                    .bg(palette.panel_bg)
                                    .border_1()
                                    .border_color(palette.panel_border)
                                    .text_size(px(10.0))
                                    .text_color(palette.panel_muted)
                                    .child(pname)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(4.0))
                            .child(
                                seg_btn(("metric-up", idx), "↑", false, palette).on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if idx > 0 {
                                            let keys = order_up.clone();
                                            this.mutate_config(cx, |c| {
                                                c.move_metric_in_order(&keys, idx, true)
                                            });
                                        }
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(("metric-down", idx), "↓", false, palette).on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if idx + 1 < total {
                                            let keys = order_down.clone();
                                            this.mutate_config(cx, |c| {
                                                c.move_metric_in_order(&keys, idx, false)
                                            });
                                        }
                                    }),
                                ),
                            ),
                    ),
            );
        }
        list
    }
}
