use super::{SettingsView, seg_btn, setting_row};
use crate::config::{AppConfig, NetworkUnit};
use crate::i18n::{tr, tr_fmt};
use crate::metrics::model::format_link_speed;
use crate::metrics::pawnio::{launch_embedded_pawnio_installer, relaunch_as_admin};
use crate::ui::theme::Palette;
use gpui::{Context, Div, FontWeight, MouseButton, div, prelude::*, px};

impl SettingsView {
    pub(super) fn render_hardware(
        &self,
        cfg: &AppConfig,
        lang: &str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let (adapters, link_bps, cpu_temp_c, cpu_temp_src_label) = {
            let s = &self.metrics.read().snapshot;
            (
                s.available_adapters.clone(),
                s.net_link_rx_bps.max(s.net_link_tx_bps),
                s.cpu_temp_c,
                s.cpu_temp_source.clone(),
            )
        };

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
                        seg_btn("pawnio-action", btn_label, cpu_temp_c.is_none(), palette)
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
                                seg_btn("temp-off-dec", "-1°C", false, palette).on_mouse_down(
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
                                seg_btn("temp-off-inc", "+1°C", false, palette).on_mouse_down(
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
                            palette,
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
                            palette,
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
                palette,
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
}
