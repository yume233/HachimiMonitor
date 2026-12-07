use crate::config::{
    AnchorMode, AppConfig, LayoutMode, NetworkUnit, ThemeMode, set_auto_start,
};
use crate::i18n::{ALL_LOCALES, tr, tr_fmt};
use crate::metrics::SharedMetrics;
use crate::metrics::model::format_link_speed;
use crate::metrics::pawnio::{launch_embedded_pawnio_installer, relaunch_as_admin};
use crate::platform::fonts::list_installed_fonts;
use crate::ui::logo::app_logo_image;
use crate::ui::theme::{Palette, resolve_palette};
use gpui::{
    Context, FontWeight, MouseButton, Window, WindowControlArea, div, img, prelude::*, px, rgba,
};
use parking_lot::RwLock;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Metrics,
    Appearance,
    Hardware,
    System,
}

impl SettingsSection {
    fn title(&self, lang: &str) -> String {
        match self {
            SettingsSection::Metrics => tr(lang, "nav_metrics"),
            SettingsSection::Appearance => tr(lang, "nav_appearance"),
            SettingsSection::Hardware => tr(lang, "nav_hardware"),
            SettingsSection::System => tr(lang, "nav_system"),
        }
    }

    fn subtitle(&self, lang: &str) -> String {
        match self {
            SettingsSection::Metrics => tr(lang, "nav_metrics_sub"),
            SettingsSection::Appearance => tr(lang, "nav_appearance_sub"),
            SettingsSection::Hardware => tr(lang, "nav_hardware_sub"),
            SettingsSection::System => tr(lang, "nav_system_sub"),
        }
    }
}

pub struct SettingsView {
    pub config: Arc<RwLock<AppConfig>>,
    pub metrics: Arc<RwLock<SharedMetrics>>,
    pub on_config_changed: Arc<dyn Fn() + Send + Sync>,
    active_section: SettingsSection,
    installed_fonts: Vec<String>,
}

impl SettingsView {
    pub fn new(
        config: Arc<RwLock<AppConfig>>,
        metrics: Arc<RwLock<SharedMetrics>>,
        on_config_changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            config,
            metrics,
            on_config_changed,
            active_section: SettingsSection::Metrics,
            installed_fonts: list_installed_fonts(),
        }
    }

    fn mutate_config(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut AppConfig)) {
        {
            let mut cfg = self.config.write();
            f(&mut cfg);
            let _ = cfg.save();
        }
        (self.on_config_changed)();
        cx.notify();
    }
}

fn seg_btn(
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

fn setting_row(
    title: String,
    desc: String,
    control: impl IntoElement,
    palette: &Palette,
) -> impl IntoElement {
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
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(palette.panel_muted)
                        .child(desc),
                ),
        )
        .child(control)
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = self.config.read().clone();
        let lang = cfg.language.as_str();
        let (adapters, link_bps, cpu_temp_c, cpu_temp_src_label) = {
            let s = &self.metrics.read().snapshot;
            (
                s.available_adapters.clone(),
                s.net_link_rx_bps.max(s.net_link_tx_bps),
                s.cpu_temp_c,
                s.cpu_temp_source.clone(),
            )
        };
        let palette = resolve_palette(cfg.theme_mode, 1.0);
        let enabled_count = cfg.enabled_metrics().len().to_string();

        let nav_items = [
            SettingsSection::Metrics,
            SettingsSection::Appearance,
            SettingsSection::Hardware,
            SettingsSection::System,
        ];

        let mut nav_col = div().flex().flex_col().gap(px(4.0));
        for (i, sec) in nav_items.iter().copied().enumerate() {
            let active = self.active_section == sec;
            let h_bg = if active {
                palette.panel_card
            } else {
                palette.panel_card_hover
            };
            nav_col = nav_col.child(
                div()
                    .id(("nav-sec", i))
                    .w_full()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(7.0))
                    .bg(if active {
                        palette.panel_card
                    } else {
                        palette.sidebar_bg
                    })
                    .border_1()
                    .border_color(if active {
                        palette.panel_border_hover
                    } else {
                        palette.sidebar_bg
                    })
                    .hover(move |s| s.bg(h_bg))
                    .text_size(px(12.5))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active {
                        palette.panel_text
                    } else {
                        palette.panel_muted
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.active_section = sec;
                            cx.notify();
                        }),
                    )
                    .child(sec.title(lang)),
            );
        }

        let sidebar = div()
            .w(px(168.0))
            .h_full()
            .p(px(12.0))
            .bg(palette.sidebar_bg)
            .border_r_1()
            .border_color(palette.panel_border)
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .px(px(6.0))
                            .text_size(px(11.0))
                            .text_color(palette.panel_muted)
                            .child(tr_fmt(lang, "enabled_count", &[("n", &enabled_count)])),
                    )
                    .child(nav_col),
            )
            .child(
                div()
                    .px(px(6.0))
                    .text_size(px(10.5))
                    .text_color(palette.panel_muted)
                    .child(tr(lang, "changes_saved")),
            );

        let content = match self.active_section {
            SettingsSection::Metrics => {
                let mut list = div().flex().flex_col().gap(px(6.0));
                let total = cfg.metrics.len();
                for (idx, item) in cfg.metrics.iter().enumerate() {
                    let kind = item.kind;
                    let enabled = item.enabled;
                    let hover_bg = palette.panel_card_hover;
                    let hover_bd = palette.panel_border_hover;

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
                                div()
                                    .id(("metric-toggle", idx))
                                    .flex_1()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.mutate_config(cx, |c| c.toggle_metric(kind));
                                        }),
                                    )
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
                                            .child(kind.display_name(lang)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_family(cfg.font_family.clone())
                                            .text_color(palette.panel_muted)
                                            .child(kind.short_label()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(4.0))
                                    .child(
                                        seg_btn(("metric-up", idx), "↑", false, &palette)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    if idx > 0 {
                                                        this.mutate_config(cx, |c| {
                                                            c.move_metric(idx, true)
                                                        });
                                                    }
                                                }),
                                            ),
                                    )
                                    .child(
                                        seg_btn(("metric-down", idx), "↓", false, &palette)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    if idx + 1 < total {
                                                        this.mutate_config(cx, |c| {
                                                            c.move_metric(idx, false)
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
            SettingsSection::Appearance => {
                let mut font_grid = div().flex().flex_col().gap(px(4.0));
                for (i, font_name) in self.installed_fonts.iter().enumerate() {
                    let active = cfg.font_family == *font_name;
                    let chosen = font_name.clone();
                    let h_bg = if active {
                        palette.accent_bg
                    } else {
                        palette.panel_card_hover
                    };
                    font_grid = font_grid.child(
                        div()
                            .id(("font-opt", i))
                            .w_full()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(if active {
                                palette.accent_bg
                            } else {
                                palette.panel_bg
                            })
                            .border_1()
                            .border_color(if active {
                                palette.accent_bg
                            } else {
                                palette.panel_border
                            })
                            .hover(move |s| s.bg(h_bg))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    let f = chosen.clone();
                                    this.mutate_config(cx, |c| c.font_family = f);
                                }),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(if active {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if active {
                                        palette.accent_text
                                    } else {
                                        palette.panel_text
                                    })
                                    .child(font_name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_family(font_name.clone())
                                    .text_color(if active {
                                        palette.accent_text
                                    } else {
                                        palette.panel_muted
                                    })
                                    .child("CPU 18% · ↑12.4M"),
                            ),
                    );
                }

                let font_card = div()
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
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.panel_text)
                                    .child(tr(lang, "font_picker_title")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_family(cfg.font_family.clone())
                                    .text_color(palette.panel_muted)
                                    .child(tr_fmt(
                                        lang,
                                        "font_picker_current",
                                        &[("font", &cfg.font_family)],
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .id("font-picker-scroll")
                            .h(px(180.0))
                            .w_full()
                            .overflow_y_scroll()
                            .pr(px(4.0))
                            .child(font_grid),
                    );

                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(setting_row(
                        tr(lang, "layout_title"),
                        tr(lang, "layout_desc"),
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .child(
                                seg_btn(
                                    "layout-dual",
                                    tr(lang, "layout_dual"),
                                    cfg.layout_mode == LayoutMode::DualRow,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| {
                                            c.layout_mode = LayoutMode::DualRow
                                        });
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(
                                    "layout-single",
                                    tr(lang, "layout_single"),
                                    cfg.layout_mode == LayoutMode::SingleRow,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| {
                                            c.layout_mode = LayoutMode::SingleRow
                                        });
                                    }),
                                ),
                            ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "font_size_title"),
                        tr(lang, "font_size_desc"),
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(seg_btn("font-dec", "−", false, &palette).on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.mutate_config(cx, |c| {
                                        c.font_size = (c.font_size - 0.5).clamp(9.5, 15.0)
                                    });
                                }),
                            ))
                            .child(
                                div()
                                    .w(px(44.0))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .font_family(cfg.font_family.clone())
                                    .text_color(palette.panel_text)
                                    .child(format!("{:.1}", cfg.font_size)),
                            )
                            .child(seg_btn("font-inc", "+", false, &palette).on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.mutate_config(cx, |c| {
                                        c.font_size = (c.font_size + 0.5).clamp(9.5, 15.0)
                                    });
                                }),
                            )),
                        &palette,
                    ))
                    .child(font_card)
                    .child(setting_row(
                        tr(lang, "anchor_title"),
                        tr(lang, "anchor_desc"),
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .child(
                                seg_btn(
                                    "anchor-tray",
                                    tr(lang, "anchor_tray_left"),
                                    cfg.anchor_mode == AnchorMode::TaskbarTrayLeft,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| {
                                            c.anchor_mode = AnchorMode::TaskbarTrayLeft
                                        });
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(
                                    "anchor-left",
                                    tr(lang, "anchor_taskbar_left"),
                                    cfg.anchor_mode == AnchorMode::TaskbarLeft,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| {
                                            c.anchor_mode = AnchorMode::TaskbarLeft
                                        });
                                    }),
                                ),
                            ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "offset_x_title"),
                        tr(lang, "offset_x_desc"),
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                seg_btn("x-closer", tr(lang, "offset_x_closer"), false, &palette)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.mutate_config(cx, |c| {
                                                c.taskbar_offset_x =
                                                    (c.taskbar_offset_x - 2).clamp(-12, 48)
                                            });
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(40.0))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .font_family(cfg.font_family.clone())
                                    .text_color(palette.panel_text)
                                    .child(format!("{}px", cfg.taskbar_offset_x)),
                            )
                            .child(
                                seg_btn("x-farther", tr(lang, "offset_x_farther"), false, &palette)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.mutate_config(cx, |c| {
                                                c.taskbar_offset_x =
                                                    (c.taskbar_offset_x + 2).clamp(-12, 48)
                                            });
                                        }),
                                    ),
                            ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "offset_y_title"),
                        tr(lang, "offset_y_desc"),
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                seg_btn("y-up", tr(lang, "offset_y_up"), false, &palette)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.mutate_config(cx, |c| {
                                                c.taskbar_offset_y =
                                                    (c.taskbar_offset_y - 1).clamp(-8, 8)
                                            });
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(40.0))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .font_family(cfg.font_family.clone())
                                    .text_color(palette.panel_text)
                                    .child(format!("{:+}px", cfg.taskbar_offset_y)),
                            )
                            .child(
                                seg_btn("y-down", tr(lang, "offset_y_down"), false, &palette)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.mutate_config(cx, |c| {
                                                c.taskbar_offset_y =
                                                    (c.taskbar_offset_y + 1).clamp(-8, 8)
                                            });
                                        }),
                                    ),
                            ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "theme_title"),
                        tr(lang, "theme_desc"),
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(5.0))
                            .child(
                                seg_btn(
                                    "theme-sys",
                                    tr(lang, "theme_system"),
                                    cfg.theme_mode == ThemeMode::System,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| c.theme_mode = ThemeMode::System);
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(
                                    "theme-dark",
                                    tr(lang, "theme_dark"),
                                    cfg.theme_mode == ThemeMode::Dark,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| c.theme_mode = ThemeMode::Dark);
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(
                                    "theme-light",
                                    tr(lang, "theme_light"),
                                    cfg.theme_mode == ThemeMode::Light,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| c.theme_mode = ThemeMode::Light);
                                    }),
                                ),
                            ),
                        &palette,
                    ))
            }
            SettingsSection::Hardware => {
                let cpu_temp_status = match cpu_temp_c {
                    Some(t) => {
                        let t_str = format!("{t:.0}");
                        format!(
                            "● {}",
                            tr_fmt(
                                lang,
                                "cpu_temp_connected",
                                &[("src", &cpu_temp_src_label), ("temp", &t_str)]
                            )
                        )
                    }
                    None if cpu_temp_src_label == "need_admin_or_service" => {
                        format!("○ {}", tr(lang, "cpu_temp_need_admin"))
                    }
                    None => format!("○ {}", tr(lang, "cpu_temp_not_found")),
                };

                let cpu_temp_card = div()
                    .w_full()
                    .p(px(12.0))
                    .rounded(px(9.0))
                    .bg(palette.panel_card)
                    .border_1()
                    .border_color(palette.panel_border)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.panel_text)
                                    .child(tr(lang, "cpu_temp_title")),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_family(cfg.font_family.clone())
                                    .text_color(if cpu_temp_c.is_some() {
                                        palette.net_down
                                    } else {
                                        palette.panel_muted
                                    })
                                    .child(cpu_temp_status),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(11.0))
                                    .text_color(palette.panel_muted)
                                    .child(tr(lang, "cpu_temp_hint")),
                            )
                            .child({
                                let need_admin = cpu_temp_src_label == "need_admin_or_service";
                                let btn_label = if need_admin {
                                    tr(lang, "pawnio_restart_admin")
                                } else {
                                    tr(lang, "pawnio_install")
                                };
                                seg_btn(
                                    "pawnio-action",
                                    btn_label,
                                    cpu_temp_c.is_none(),
                                    &palette,
                                )
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    if need_admin {
                                        if relaunch_as_admin().is_ok() {
                                            cx.quit();
                                        }
                                    } else {
                                        let _ = launch_embedded_pawnio_installer();
                                    }
                                })
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(palette.panel_muted)
                                    .child(tr(lang, "cpu_temp_offset")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        seg_btn("temp-off-dec", "-1°C", false, &palette)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.mutate_config(cx, |c| {
                                                        c.cpu_temp_offset_c =
                                                            (c.cpu_temp_offset_c - 1).clamp(-15, 15)
                                                    });
                                                }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(44.0))
                                            .flex()
                                            .justify_center()
                                            .text_size(px(11.5))
                                            .font_family(cfg.font_family.clone())
                                            .text_color(palette.panel_text)
                                            .child(format!("{:+}°C", cfg.cpu_temp_offset_c)),
                                    )
                                    .child(
                                        seg_btn("temp-off-inc", "+1°C", false, &palette)
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, _, _, cx| {
                                                    this.mutate_config(cx, |c| {
                                                        c.cpu_temp_offset_c =
                                                            (c.cpu_temp_offset_c + 1).clamp(-15, 15)
                                                    });
                                                }),
                                            ),
                                    ),
                            ),
                    );

                let mut adapter_rows = div().flex().flex_col().gap(px(6.0)).child({
                    let active = cfg.network_adapter.is_none();
                    let h_bg = if active {
                        palette.accent_bg
                    } else {
                        palette.panel_card_hover
                    };
                    div()
                        .id("net-adapter-all")
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(if active {
                            palette.accent_bg
                        } else {
                            palette.panel_bg
                        })
                        .border_1()
                        .border_color(if active {
                            palette.accent_bg
                        } else {
                            palette.panel_border
                        })
                        .hover(move |s| s.bg(h_bg))
                        .text_size(px(12.0))
                        .text_color(if active {
                            palette.accent_text
                        } else {
                            palette.panel_text
                        })
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.network_adapter = None);
                            }),
                        )
                        .child(format!(
                            "{} {}",
                            if active { "●" } else { "○" },
                            tr(lang, "net_adapter_all")
                        ))
                });

                for (i, ad) in adapters.iter().enumerate() {
                    let chosen = ad.clone();
                    let active = cfg.network_adapter.as_deref() == Some(ad.as_str());
                    let h_bg = if active {
                        palette.accent_bg
                    } else {
                        palette.panel_card_hover
                    };
                    adapter_rows = adapter_rows.child(
                        div()
                            .id(("net-adapter", i))
                            .w_full()
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(if active {
                                palette.accent_bg
                            } else {
                                palette.panel_bg
                            })
                            .border_1()
                            .border_color(if active {
                                palette.accent_bg
                            } else {
                                palette.panel_border
                            })
                            .hover(move |s| s.bg(h_bg))
                            .text_size(px(12.0))
                            .text_color(if active {
                                palette.accent_text
                            } else {
                                palette.panel_text
                            })
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    let c_ad = chosen.clone();
                                    this.mutate_config(cx, |c| c.network_adapter = Some(c_ad));
                                }),
                            )
                            .child(format!("{} {}", if active { "●" } else { "○" }, ad)),
                    );
                }

                let link_str = format_link_speed(link_bps);
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(cpu_temp_card)
                    .child(setting_row(
                        tr(lang, "net_unit_title"),
                        tr_fmt(lang, "net_unit_desc", &[("link", &link_str)]),
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .child(
                                seg_btn(
                                    "unit-bytes",
                                    "KB/s · MB/s",
                                    cfg.network_unit == NetworkUnit::BytesPerSec,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| {
                                            c.network_unit = NetworkUnit::BytesPerSec
                                        });
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(
                                    "unit-bits",
                                    "Kbps · Mbps",
                                    cfg.network_unit == NetworkUnit::BitsPerSec,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| {
                                            c.network_unit = NetworkUnit::BitsPerSec
                                        });
                                    }),
                                ),
                            ),
                        &palette,
                    ))
                    .child(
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
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.panel_text)
                                    .child(tr(lang, "net_adapter_title")),
                            )
                            .child(adapter_rows),
                    )
            }
            SettingsSection::System => {
                let mut lang_btns = div().flex().flex_row().flex_wrap().gap(px(5.0));
                for (i, loc) in ALL_LOCALES.iter().enumerate() {
                    let code = loc.code;
                    lang_btns = lang_btns.child(
                        seg_btn(("lang-opt", i), loc.name, cfg.language == code, &palette)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.mutate_config(cx, |c| c.language = code.to_string());
                                }),
                            ),
                    );
                }

                let on_txt = tr(lang, "state_on");
                let off_txt = tr(lang, "state_off");

                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(setting_row(
                        tr(lang, "lang_title"),
                        tr(lang, "lang_desc"),
                        lang_btns,
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "refresh_title"),
                        tr(lang, "refresh_desc"),
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.0))
                            .child(
                                seg_btn(
                                    "rate-500",
                                    "500ms",
                                    cfg.refresh_interval_ms == 500,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| c.refresh_interval_ms = 500);
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(
                                    "rate-1000",
                                    "1000ms",
                                    cfg.refresh_interval_ms == 1000,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| c.refresh_interval_ms = 1000);
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(
                                    "rate-2000",
                                    "2000ms",
                                    cfg.refresh_interval_ms == 2000,
                                    &palette,
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.mutate_config(cx, |c| c.refresh_interval_ms = 2000);
                                    }),
                                ),
                            ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "anim_title"),
                        tr(lang, "anim_desc"),
                        seg_btn(
                            "toggle-anim",
                            if cfg.smooth_animation {
                                on_txt.clone()
                            } else {
                                off_txt.clone()
                            },
                            cfg.smooth_animation,
                            &palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.smooth_animation = !c.smooth_animation
                                });
                            }),
                        ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "fullscreen_title"),
                        tr(lang, "fullscreen_desc"),
                        seg_btn(
                            "toggle-fs",
                            if cfg.hide_on_fullscreen {
                                on_txt.clone()
                            } else {
                                off_txt.clone()
                            },
                            cfg.hide_on_fullscreen,
                            &palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.hide_on_fullscreen = !c.hide_on_fullscreen
                                });
                            }),
                        ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "click_through_title"),
                        tr(lang, "click_through_desc"),
                        seg_btn(
                            "toggle-ct",
                            if cfg.click_through {
                                on_txt.clone()
                            } else {
                                off_txt.clone()
                            },
                            cfg.click_through,
                            &palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.click_through = !c.click_through);
                            }),
                        ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "autostart_title"),
                        tr(lang, "autostart_desc"),
                        seg_btn(
                            "toggle-autostart",
                            if cfg.auto_start { on_txt } else { off_txt },
                            cfg.auto_start,
                            &palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                let next = !this.config.read().auto_start;
                                if set_auto_start(next).is_ok() {
                                    this.mutate_config(cx, |c| c.auto_start = next);
                                }
                            }),
                        ),
                        &palette,
                    ))
                    .child(setting_row(
                        tr(lang, "config_title"),
                        format!("{}", AppConfig::config_path().display()),
                        seg_btn("reset-default", tr(lang, "reset_btn"), false, &palette)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.mutate_config(cx, |c| {
                                        let auto_start = c.auto_start;
                                        let lang_keep = c.language.clone();
                                        *c = AppConfig::default();
                                        c.auto_start = auto_start;
                                        c.language = lang_keep;
                                    });
                                }),
                            ),
                        &palette,
                    ))
            }
        };

        let custom_titlebar = div()
            .w_full()
            .h(px(40.0))
            .flex()
            .flex_row()
            .items_center()
            .border_b_1()
            .border_color(palette.panel_border)
            .child(
                div()
                    .w(px(168.0))
                    .h_full()
                    .px(px(12.0))
                    .bg(palette.sidebar_bg)
                    .border_r_1()
                    .border_color(palette.panel_border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .window_control_area(WindowControlArea::Drag)
                    .child(img(app_logo_image()).size(px(22.0)).rounded_full())
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.panel_text)
                            .child("HachimiMonitor"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .bg(palette.panel_bg)
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .px(px(16.0))
                            .flex()
                            .items_center()
                            .window_control_area(WindowControlArea::Drag)
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(palette.panel_muted)
                                    .child(tr(lang, "app_settings")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .pr(px(6.0))
                            .gap(px(4.0))
                            .child(
                                div()
                                    .id("win-btn-min")
                                    .w(px(30.0))
                                    .h(px(26.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .text_color(palette.panel_muted)
                                    .hover(|s| {
                                        s.bg(palette.panel_card_hover)
                                            .text_color(palette.panel_text)
                                    })
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                                        window.minimize_window();
                                    })
                                    .child("—"),
                            )
                            .child(
                                div()
                                    .id("win-btn-close")
                                    .w(px(30.0))
                                    .h(px(26.0))
                                    .rounded(px(6.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .text_color(palette.panel_muted)
                                    .hover(|s| {
                                        s.bg(rgba(0xEF4444FF)).text_color(rgba(0xFFFFFFFF))
                                    })
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                                        window.remove_window();
                                    })
                                    .child("✕"),
                            ),
                    ),
            );

        div()
            .size_full()
            .bg(palette.panel_bg)
            .border_1()
            .border_color(palette.panel_border)
            .flex()
            .flex_col()
            .child(custom_titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_row()
                    .child(sidebar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .p(px(18.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .pb(px(8.0))
                                    .border_b_1()
                                    .border_color(palette.panel_border)
                                    .child(
                                        div()
                                            .text_size(px(15.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(palette.panel_text)
                                            .child(self.active_section.title(lang)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(palette.panel_muted)
                                            .child(self.active_section.subtitle(lang)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("settings-scroll-body")
                                    .flex_1()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .pr(px(4.0))
                                    .child(content),
                            ),
                    ),
            )
    }
}
