use super::{SettingsView, seg_btn, setting_row};
use crate::config::{AnchorMode, AppConfig, BarTextEffect, BarVisualMode, LayoutMode, ThemeMode};
use crate::i18n::{tr, tr_fmt};
use crate::ui::theme::Palette;
use gpui::{Context, Div, FontWeight, MouseButton, div, prelude::*, px, rgba};

impl SettingsView {
    pub(super) fn render_appearance(
        &self,
        cfg: &AppConfig,
        lang: &str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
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
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.layout_mode = LayoutMode::DualRow);
                            }),
                        ),
                    )
                    .child(
                        seg_btn(
                            "layout-single",
                            tr(lang, "layout_single"),
                            cfg.layout_mode == LayoutMode::SingleRow,
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.layout_mode = LayoutMode::SingleRow);
                            }),
                        ),
                    ),
                palette,
            ))
            .child(setting_row(
                tr(lang, "font_size_title"),
                tr(lang, "font_size_desc"),
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(seg_btn("font-dec", "−", false, palette).on_mouse_down(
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
                    .child(seg_btn("font-inc", "+", false, palette).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.mutate_config(cx, |c| {
                                c.font_size = (c.font_size + 0.5).clamp(9.5, 15.0)
                            });
                        }),
                    )),
                palette,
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
                            palette,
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
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.anchor_mode = AnchorMode::TaskbarLeft);
                            }),
                        ),
                    ),
                palette,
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
                        seg_btn("x-closer", tr(lang, "offset_x_closer"), false, palette)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.mutate_config(cx, |c| {
                                        c.taskbar_offset_x = (c.taskbar_offset_x - 2).clamp(-12, 48)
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
                        seg_btn("x-farther", tr(lang, "offset_x_farther"), false, palette)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.mutate_config(cx, |c| {
                                        c.taskbar_offset_x = (c.taskbar_offset_x + 2).clamp(-12, 48)
                                    });
                                }),
                            ),
                    ),
                palette,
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
                        seg_btn("y-up", tr(lang, "offset_y_up"), false, palette).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.taskbar_offset_y = (c.taskbar_offset_y - 1).clamp(-8, 8)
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
                        seg_btn("y-down", tr(lang, "offset_y_down"), false, palette).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.taskbar_offset_y = (c.taskbar_offset_y + 1).clamp(-8, 8)
                                });
                            }),
                        ),
                    ),
                palette,
            ))
            .child(setting_row(
                tr(lang, "bar_visual_title"),
                tr(lang, "bar_visual_desc"),
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.0))
                    .child(
                        seg_btn(
                            "visual-heat",
                            tr(lang, "bar_visual_heat"),
                            cfg.bar_visual_mode == BarVisualMode::TextHeat,
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.bar_visual_mode = BarVisualMode::TextHeat
                                });
                            }),
                        ),
                    )
                    .child(
                        seg_btn(
                            "visual-progress",
                            tr(lang, "bar_visual_progress"),
                            cfg.bar_visual_mode == BarVisualMode::ProgressBar,
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.bar_visual_mode = BarVisualMode::ProgressBar
                                });
                            }),
                        ),
                    ),
                palette,
            ))
            .child(setting_row(
                tr(lang, "bar_text_color_title"),
                tr(lang, "bar_text_color_desc"),
                {
                    let presets: [(&str, u32); 6] = [
                        ("#FFFFFF", 0xFFFF_FFFF),
                        ("#D4D4D8", 0xD4D4_D8FF),
                        ("#7DD3FC", 0x7DD3_FCFF),
                        ("#86EFAC", 0x86EF_ACFF),
                        ("#FDE68A", 0xFDE6_8AFF),
                        ("#18181B", 0x1818_1BFF),
                    ];
                    let mut row = div().flex().flex_row().items_center().gap(px(6.0)).child(
                        seg_btn(
                            "txt-color-auto",
                            tr(lang, "theme_system"),
                            cfg.bar_text_color.is_none(),
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.bar_text_color = None);
                            }),
                        ),
                    );
                    for (idx, (hex_str, swatch_rgba)) in presets.iter().enumerate() {
                        let active = cfg
                            .bar_text_color
                            .as_deref()
                            .is_some_and(|c| c.eq_ignore_ascii_case(hex_str));
                        let chosen = (*hex_str).to_string();
                        row = row.child(
                            div()
                                .id(("txt-color-swatch", idx))
                                .w(px(20.0))
                                .h(px(20.0))
                                .rounded_full()
                                .bg(rgba(*swatch_rgba))
                                .border_2()
                                .border_color(if active {
                                    palette.accent_bg
                                } else {
                                    palette.panel_border_hover
                                })
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        let v = chosen.clone();
                                        this.mutate_config(cx, |c| c.bar_text_color = Some(v));
                                    }),
                                ),
                        );
                    }
                    row
                },
                palette,
            ))
            .child(setting_row(
                tr(lang, "bar_text_effect_title"),
                tr(lang, "bar_text_effect_desc"),
                div()
                    .flex()
                    .flex_row()
                    .gap(px(5.0))
                    .child(
                        seg_btn(
                            "txt-fx-none",
                            tr(lang, "bar_text_effect_none"),
                            cfg.bar_text_effect == BarTextEffect::None,
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.bar_text_effect = BarTextEffect::None);
                            }),
                        ),
                    )
                    .child(
                        seg_btn(
                            "txt-fx-shadow",
                            tr(lang, "bar_text_effect_shadow"),
                            cfg.bar_text_effect == BarTextEffect::Shadow,
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.bar_text_effect = BarTextEffect::Shadow
                                });
                            }),
                        ),
                    )
                    .child(
                        seg_btn(
                            "txt-fx-outline",
                            tr(lang, "bar_text_effect_outline"),
                            cfg.bar_text_effect == BarTextEffect::Outline,
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| {
                                    c.bar_text_effect = BarTextEffect::Outline
                                });
                            }),
                        ),
                    ),
                palette,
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
                            palette,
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
                            palette,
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
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.theme_mode = ThemeMode::Light);
                            }),
                        ),
                    ),
                palette,
            ))
    }
}
