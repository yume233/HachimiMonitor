use super::{SettingsView, seg_btn};
use crate::config::AppConfig;
use crate::ui::theme::Palette;
use gpui::{Context, Div, MouseButton, div, prelude::*, px};

impl SettingsView {
    pub(super) fn render_metrics(
        &self,
        cfg: &AppConfig,
        lang: &str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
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
                                seg_btn(("metric-up", idx), "↑", false, palette).on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if idx > 0 {
                                            this.mutate_config(cx, |c| c.move_metric(idx, true));
                                        }
                                    }),
                                ),
                            )
                            .child(
                                seg_btn(("metric-down", idx), "↓", false, palette).on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if idx + 1 < total {
                                            this.mutate_config(cx, |c| c.move_metric(idx, false));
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
