use crate::config::AppConfig;
use crate::i18n::tr;
use crate::plugins::PluginHost;
use crate::plugins::manifest::{PluginManifest, SettingFieldKind};
use crate::ui::theme::{Palette, heat_ramp_color, resolve_palette};
use gpui::{
    Context, FontWeight, MouseButton, Window, WindowControlArea, div, prelude::*, px, rgba,
};
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct PluginConfigView {
    pub config: Arc<RwLock<AppConfig>>,
    pub plugin_host: Arc<PluginHost>,
    pub plugin_id: String,
    pub manifest: PluginManifest,
    pub values: BTreeMap<String, toml::Value>,
    pub save_error: Option<String>,
}

impl PluginConfigView {
    pub fn new(
        config: Arc<RwLock<AppConfig>>,
        plugin_host: Arc<PluginHost>,
        plugin_id: String,
        manifest: PluginManifest,
    ) -> Self {
        let values = plugin_host.get_plugin_settings(&plugin_id);
        Self {
            config,
            plugin_host,
            plugin_id,
            manifest,
            values,
            save_error: None,
        }
    }

    fn set_value(&mut self, key: String, val: toml::Value, cx: &mut Context<Self>) {
        self.values.insert(key, val);
        match self
            .plugin_host
            .update_plugin_settings(&self.plugin_id, self.values.clone())
        {
            Ok(()) => self.save_error = None,
            Err(e) => self.save_error = Some(e),
        }
        cx.notify();
    }
}

fn ctrl_btn(
    id: impl Into<gpui::ElementId>,
    label: impl Into<String>,
    active: bool,
    palette: &Palette,
) -> gpui::Stateful<gpui::Div> {
    let h_bg = if active {
        palette.accent_bg
    } else {
        palette.panel_card_hover
    };
    let h_bd = if active {
        palette.accent_bg
    } else {
        palette.panel_border_hover
    };
    div()
        .id(id)
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(6.0))
        .text_size(px(11.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .bg(if active {
            palette.accent_bg
        } else {
            palette.panel_bg
        })
        .text_color(if active {
            palette.accent_text
        } else {
            palette.panel_text
        })
        .border_1()
        .border_color(if active {
            palette.accent_bg
        } else {
            palette.panel_border
        })
        .hover(move |s| s.bg(h_bg).border_color(h_bd))
        .cursor_pointer()
        .whitespace_nowrap()
        .child(label.into())
}

impl Render for PluginConfigView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = self.config.read().clone();
        let lang = cfg.language.as_str();
        let palette = resolve_palette(cfg.theme_mode, 0.0);
        let plugin_id_for_dir = self.plugin_id.clone();

        let mut fields_col = div().flex().flex_col().gap(px(10.0));
        if self.manifest.settings_schema.is_empty() {
            fields_col = fields_col.child(
                div()
                    .w_full()
                    .p(px(16.0))
                    .rounded(px(9.0))
                    .bg(palette.panel_card)
                    .border_1()
                    .border_color(palette.panel_border)
                    .text_size(px(12.0))
                    .text_color(palette.panel_muted)
                    .child(tr(lang, "plugin_cfg_empty")),
            );
        } else {
            for (idx, field) in self.manifest.settings_schema.iter().enumerate() {
                let current_val = self.values.get(&field.key).cloned();
                let control: gpui::AnyElement = match field.kind {
                    SettingFieldKind::Toggle => {
                        let on = current_val
                            .as_ref()
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        let key = field.key.clone();
                        ctrl_btn(
                            ("plug-cfg-toggle", idx),
                            if on {
                                tr(lang, "status_on")
                            } else {
                                tr(lang, "status_off")
                            },
                            on,
                            &palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_value(key.clone(), toml::Value::Boolean(!on), cx);
                            }),
                        )
                        .into_any_element()
                    }
                    SettingFieldKind::Number => {
                        let cur = current_val
                            .as_ref()
                            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
                            .unwrap_or_else(|| field.min.unwrap_or(0.0));
                        let step = field.step.unwrap_or(1.0).max(0.1);
                        let min_v = field.min.unwrap_or(f64::MIN);
                        let max_v = field.max.unwrap_or(f64::MAX);
                        let key_dec = field.key.clone();
                        let key_inc = field.key.clone();
                        let formatted = if (step - step.round()).abs() < 1e-6 {
                            format!("{cur:.0}")
                        } else {
                            format!("{cur:.1}")
                        };
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                ctrl_btn(("plug-cfg-dec", idx), "-", false, &palette)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            let next = (cur - step).clamp(min_v, max_v);
                                            this.set_value(
                                                key_dec.clone(),
                                                toml::Value::Float(next),
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .min_w(px(46.0))
                                    .text_center()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.panel_text)
                                    .child(formatted),
                            )
                            .child(
                                ctrl_btn(("plug-cfg-inc", idx), "+", false, &palette)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            let next = (cur + step).clamp(min_v, max_v);
                                            this.set_value(
                                                key_inc.clone(),
                                                toml::Value::Float(next),
                                                cx,
                                            );
                                        }),
                                    ),
                            )
                            .into_any_element()
                    }
                    SettingFieldKind::Select => {
                        let cur = current_val
                            .as_ref()
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let mut row = div().flex().flex_row().flex_wrap().gap(px(6.0));
                        for (oi, opt) in field.options.iter().enumerate() {
                            let active = *opt == cur;
                            let key = field.key.clone();
                            let opt_val = opt.clone();
                            row = row.child(
                                ctrl_btn(
                                    ("plug-cfg-opt", idx * 100 + oi),
                                    opt.clone(),
                                    active,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_value(
                                            key.clone(),
                                            toml::Value::String(opt_val.clone()),
                                            cx,
                                        );
                                    }),
                                ),
                            );
                        }
                        row.into_any_element()
                    }
                    SettingFieldKind::Text => {
                        let cur = current_val
                            .as_ref()
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        div()
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded(px(6.0))
                            .bg(palette.panel_bg)
                            .border_1()
                            .border_color(palette.panel_border)
                            .text_size(px(11.5))
                            .text_color(palette.panel_text)
                            .child(if cur.is_empty() {
                                tr(lang, "plugin_cfg_unset")
                            } else {
                                cur
                            })
                            .into_any_element()
                    }
                };

                fields_col = fields_col.child(
                    div()
                        .w_full()
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(9.0))
                        .bg(palette.panel_card)
                        .border_1()
                        .border_color(palette.panel_border)
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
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
                                        .child(field.label.clone()),
                                )
                                .children(if field.description.is_empty() {
                                    None
                                } else {
                                    Some(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(palette.panel_muted)
                                            .child(field.description.clone()),
                                    )
                                }),
                        )
                        .child(div().flex_shrink_0().child(control)),
                );
            }
        }

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette.panel_bg)
            .text_color(palette.panel_text)
            .font_family("Segoe UI")
            // Custom frameless draggable titlebar
            .child(
                div()
                    .w_full()
                    .h(px(40.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .bg(palette.panel_bg)
                    .border_b_1()
                    .border_color(palette.panel_border)
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .px(px(16.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .window_control_area(WindowControlArea::Drag)
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.panel_text)
                                    .child(self.manifest.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(palette.panel_muted)
                                    .child(format!("v{}", self.manifest.version)),
                            ),
                    )
                    .child(
                        div()
                            .id("plug-cfg-close")
                            .w(px(42.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(11.5))
                            .text_color(palette.panel_muted)
                            .hover(|s| s.bg(rgba(0xe81123ff)).text_color(rgba(0xffffffff)))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.remove_window();
                            })
                            .child("✕"),
                    ),
            )
            // Body
            .child(
                div()
                    .id("plug-cfg-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(fields_col)
                    .children(self.save_error.as_ref().map(|err| {
                        let crit = heat_ramp_color(&palette, 1.0);
                        div()
                            .px(px(10.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(palette.panel_card)
                            .border_1()
                            .border_color(crit)
                            .text_size(px(11.0))
                            .text_color(crit)
                            .child(err.clone())
                    })),
            )
            // Footer
            .child(
                div()
                    .w_full()
                    .px(px(18.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(palette.panel_border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(palette.panel_muted)
                            .child(tr(lang, "auto_save")),
                    )
                    .child(
                        ctrl_btn(
                            "plug-cfg-open-data",
                            tr(lang, "plugin_open_data_dir"),
                            false,
                            &palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, _, _| {
                                let dir = AppConfig::plugin_data_dir(&plugin_id_for_dir);
                                let _ = std::fs::create_dir_all(&dir);
                                let _ =
                                    std::process::Command::new("explorer.exe").arg(&dir).spawn();
                            },
                        ),
                    ),
            )
    }
}
