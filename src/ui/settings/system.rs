use super::{SettingsView, seg_btn, setting_row};
use crate::config::{AppConfig, set_auto_start};
use crate::i18n::{ALL_LOCALES, tr};
use crate::ui::theme::Palette;
use gpui::{Context, Div, MouseButton, div, prelude::*, px};

impl SettingsView {
    pub(super) fn render_system(
        &self,
        cfg: &AppConfig,
        lang: &str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut lang_btns = div().flex().flex_row().flex_wrap().gap(px(5.0));
        for (i, loc) in ALL_LOCALES.iter().enumerate() {
            let code = loc.code;
            lang_btns = lang_btns.child(
                seg_btn(("lang-opt", i), loc.name, cfg.language == code, palette).on_mouse_down(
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
                palette,
            ))
            .child(setting_row(
                tr(lang, "refresh_title"),
                tr(lang, "refresh_desc"),
                div()
                    .flex()
                    .flex_row()
                    .gap(px(6.0))
                    .child(
                        seg_btn("rate-500", "500ms", cfg.refresh_interval_ms == 500, palette)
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
                            palette,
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
                            palette,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.mutate_config(cx, |c| c.refresh_interval_ms = 2000);
                            }),
                        ),
                    ),
                palette,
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
                    palette,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.mutate_config(cx, |c| c.smooth_animation = !c.smooth_animation);
                    }),
                ),
                palette,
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
                    palette,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.mutate_config(cx, |c| c.hide_on_fullscreen = !c.hide_on_fullscreen);
                    }),
                ),
                palette,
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
                    palette,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.mutate_config(cx, |c| c.click_through = !c.click_through);
                    }),
                ),
                palette,
            ))
            .child(setting_row(
                tr(lang, "autostart_title"),
                tr(lang, "autostart_desc"),
                seg_btn(
                    "toggle-autostart",
                    if cfg.auto_start { on_txt } else { off_txt },
                    cfg.auto_start,
                    palette,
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
                palette,
            ))
            .child(setting_row(
                tr(lang, "config_title"),
                format!("{}", AppConfig::config_path().display()),
                seg_btn("reset-default", tr(lang, "reset_btn"), false, palette).on_mouse_down(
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
                palette,
            ))
    }
}
