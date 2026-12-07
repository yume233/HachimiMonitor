use super::{SettingsView, seg_btn};
use crate::config::PluginUserRecord;
use crate::i18n::tr;
use crate::plugins::manifest::PermissionRisk;
use crate::plugins::{PluginStatus, open_plugins_folder};
use crate::ui::theme::{Palette, heat_ramp_color};
use gpui::{Context, Div, FontWeight, MouseButton, div, prelude::*, px};

impl SettingsView {
    pub(super) fn render_plugins(
        &self,
        lang: &str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let snap = self.plugin_host.ui_snapshot();
        let dir_display = format!("{}", self.plugin_host.plugins_dir().display());
        let mut col = div().flex().flex_col().gap(px(10.0));

        // Top toolbar: plugins folder + rescan
        col = col.child(
            div()
                .w_full()
                .p(px(12.0))
                .rounded(px(9.0))
                .bg(palette.panel_card)
                .border_1()
                .border_color(palette.panel_border)
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(palette.panel_text)
                                .child(tr(lang, "plugins_dir_title")),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(palette.panel_muted)
                                .child(dir_display),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .flex_row()
                        .gap(px(6.0))
                        .child(
                            seg_btn(
                                "btn-plugins-open-dir",
                                tr(lang, "plugins_open_dir"),
                                false,
                                palette,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                |_, _, _| {
                                    open_plugins_folder();
                                },
                            ),
                        )
                        .child(
                            seg_btn(
                                "btn-plugins-rescan",
                                tr(lang, "plugins_rescan"),
                                false,
                                palette,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    let cfg_now = this.config.read().clone();
                                    this.plugin_host.rescan(&cfg_now);
                                    (this.on_config_changed)();
                                    cx.notify();
                                }),
                            ),
                        ),
                ),
        );

        // Sandbox security note
        col = col.child(
            div()
                .w_full()
                .px(px(12.0))
                .py(px(9.0))
                .rounded(px(9.0))
                .bg(palette.panel_card)
                .border_1()
                .border_color(palette.panel_border)
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.panel_text)
                        .child(tr(lang, "plugins_security_title")),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(palette.panel_muted)
                        .child(tr(lang, "plugins_security_desc")),
                ),
        );

        if snap.summaries.is_empty() {
            col = col.child(
                div()
                    .w_full()
                    .p(px(18.0))
                    .rounded(px(9.0))
                    .bg(palette.panel_card)
                    .border_1()
                    .border_color(palette.panel_border)
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.panel_text)
                            .child(tr(lang, "plugins_empty_title")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(palette.panel_muted)
                            .child(tr(lang, "plugins_empty_desc")),
                    ),
            );
            return col;
        }

        let ok_color = palette.net_down;
        let warn_color = heat_ramp_color(palette, 0.55);
        let crit_color = heat_ramp_color(palette, 1.0);

        for (idx, p) in snap.summaries.iter().enumerate() {
            let (status_color, status_text) = match &p.status {
                PluginStatus::Running => (ok_color, tr(lang, "plugin_status_running")),
                PluginStatus::Disabled => (palette.panel_muted, tr(lang, "plugin_status_disabled")),
                PluginStatus::NeedsApproval { .. } => {
                    (warn_color, tr(lang, "plugin_status_approval"))
                }
                PluginStatus::Faulted(err) => (
                    crit_color,
                    format!("{}: {err}", tr(lang, "plugin_status_faulted")),
                ),
                PluginStatus::Invalid(err) => (
                    crit_color,
                    format!("{}: {err}", tr(lang, "plugin_status_invalid")),
                ),
            };

            let title = p
                .manifest
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| p.id.clone());
            let version_author = p
                .manifest
                .as_ref()
                .map(|m| {
                    if m.author.is_empty() {
                        format!("v{}", m.version)
                    } else {
                        format!("v{} · {}", m.version, m.author)
                    }
                })
                .unwrap_or_default();
            let desc = p
                .manifest
                .as_ref()
                .map(|m| m.description.clone())
                .unwrap_or_default();

            let mut perm_row = div().flex().flex_row().flex_wrap().gap(px(5.0));
            if let Some(m) = &p.manifest {
                for perm in &m.permissions {
                    let chip_color = match perm.risk() {
                        PermissionRisk::Low => palette.panel_muted,
                        PermissionRisk::Medium => warn_color,
                        PermissionRisk::High => crit_color,
                    };
                    perm_row = perm_row.child(
                        div()
                            .px(px(7.0))
                            .py(px(2.0))
                            .rounded(px(5.0))
                            .bg(palette.panel_bg)
                            .border_1()
                            .border_color(palette.panel_border)
                            .text_size(px(10.0))
                            .text_color(chip_color)
                            .child(tr(lang, perm.i18n_key())),
                    );
                }
            }

            let mut actions = div().flex().flex_row().items_center().gap(px(6.0));
            if p.has_settings_window {
                let pid_cfg = p.id.clone();
                let on_open_cfg = self.on_open_plugin_config.clone();
                actions = actions.child(
                    seg_btn(
                        ("plug-open-cfg", idx),
                        tr(lang, "plugin_btn_config"),
                        false,
                        palette,
                    )
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        (on_open_cfg)(pid_cfg.clone());
                    }),
                );
            }

            if let Some(m) = &p.manifest {
                if matches!(p.status, PluginStatus::Faulted(_)) {
                    let pid_retry = p.id.clone();
                    actions = actions.child(
                        seg_btn(
                            ("plug-retry", idx),
                            tr(lang, "plugin_btn_retry"),
                            false,
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                let cfg_now = this.config.read().clone();
                                this.plugin_host.retry_plugin(&pid_retry, &cfg_now);
                                (this.on_config_changed)();
                                cx.notify();
                            }),
                        ),
                    );
                }

                let pid_toggle = p.id.clone();
                let required_perms = m.permissions.clone();
                let needs_approval = matches!(p.status, PluginStatus::NeedsApproval { .. })
                    || (!p.enabled && !required_perms.is_empty());
                let btn_label =
                    if p.enabled && !matches!(p.status, PluginStatus::NeedsApproval { .. }) {
                        tr(lang, "plugin_btn_disable")
                    } else if needs_approval {
                        tr(lang, "plugin_btn_approve_enable")
                    } else {
                        tr(lang, "plugin_btn_enable")
                    };
                let is_active =
                    p.enabled && !matches!(p.status, PluginStatus::NeedsApproval { .. });

                actions = actions.child(
                    seg_btn(("plug-toggle", idx), btn_label, is_active, palette).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let pid = pid_toggle.clone();
                            let perms = required_perms.clone();
                            this.mutate_config(cx, |c| {
                                let rec = c.plugins.entry(pid).or_default();
                                if is_active {
                                    rec.enabled = false;
                                } else {
                                    rec.granted_permissions = perms;
                                    rec.enabled = true;
                                }
                            });
                        }),
                    ),
                );
            }

            let mut bar_metric_toggles = div().flex().flex_row().flex_wrap().gap(px(5.0));
            let mut declared_ids: Vec<(String, String)> = Vec::new();
            if let Some(m) = &p.manifest {
                for dm in &m.bar_metrics {
                    let label = if dm.display_name.is_empty() {
                        dm.label.clone()
                    } else {
                        format!("{} ({})", dm.display_name, dm.label)
                    };
                    declared_ids.push((dm.id.clone(), label));
                }
            }
            for lm in &p.latest_metrics {
                if !declared_ids.iter().any(|(id, _)| id == &lm.id) {
                    let label = if lm.display_name.is_empty() {
                        lm.label.clone()
                    } else {
                        format!("{} ({})", lm.display_name, lm.label)
                    };
                    declared_ids.push((lm.id.clone(), label));
                }
            }
            for (mi, (mid, mlabel)) in declared_ids.iter().enumerate() {
                let shown = !p.disabled_bar_metrics.contains(mid);
                let pid_m = p.id.clone();
                let mid_c = mid.clone();
                bar_metric_toggles = bar_metric_toggles.child(
                    seg_btn(
                        ("plug-metric-toggle", idx * 100 + mi),
                        mlabel.clone(),
                        shown,
                        palette,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let pid = pid_m.clone();
                            let mid = mid_c.clone();
                            this.mutate_config(cx, |c| {
                                let rec = c
                                    .plugins
                                    .entry(pid)
                                    .or_insert_with(PluginUserRecord::default);
                                if let Some(pos) =
                                    rec.disabled_bar_metrics.iter().position(|x| x == &mid)
                                {
                                    rec.disabled_bar_metrics.remove(pos);
                                } else {
                                    rec.disabled_bar_metrics.push(mid);
                                }
                            });
                        }),
                    ),
                );
            }

            col = col.child(
                div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(9.0))
                    .bg(palette.panel_card)
                    .border_1()
                    .border_color(palette.panel_border)
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.panel_text)
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(palette.panel_muted)
                                                    .child(version_author),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(status_color)
                                            .child(format!("● {status_text}")),
                                    ),
                            )
                            .child(actions),
                    )
                    .children(if desc.is_empty() {
                        None
                    } else {
                        Some(
                            div()
                                .text_size(px(11.0))
                                .text_color(palette.panel_muted)
                                .child(desc),
                        )
                    })
                    .child(perm_row)
                    .children(if declared_ids.is_empty() {
                        None
                    } else {
                        Some(bar_metric_toggles)
                    }),
            );
        }

        col
    }
}
