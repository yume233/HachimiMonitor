mod appearance;
mod hardware;
mod metrics;
mod plugins;
mod system;

use crate::config::AppConfig;
use crate::i18n::{tr, tr_fmt};
use crate::metrics::SharedMetrics;
use crate::platform::fonts::list_installed_fonts;
use crate::plugins::PluginHost;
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
    Plugins,
    System,
}

impl SettingsSection {
    fn title(&self, lang: &str) -> String {
        match self {
            SettingsSection::Metrics => tr(lang, "nav_metrics"),
            SettingsSection::Appearance => tr(lang, "nav_appearance"),
            SettingsSection::Hardware => tr(lang, "nav_hardware"),
            SettingsSection::Plugins => tr(lang, "nav_plugins"),
            SettingsSection::System => tr(lang, "nav_system"),
        }
    }

    fn subtitle(&self, lang: &str) -> String {
        match self {
            SettingsSection::Metrics => tr(lang, "nav_metrics_sub"),
            SettingsSection::Appearance => tr(lang, "nav_appearance_sub"),
            SettingsSection::Hardware => tr(lang, "nav_hardware_sub"),
            SettingsSection::Plugins => tr(lang, "nav_plugins_sub"),
            SettingsSection::System => tr(lang, "nav_system_sub"),
        }
    }
}

pub struct SettingsView {
    pub config: Arc<RwLock<AppConfig>>,
    pub metrics: Arc<RwLock<SharedMetrics>>,
    pub plugin_host: Arc<PluginHost>,
    pub on_config_changed: Arc<dyn Fn() + Send + Sync>,
    pub on_open_plugin_config: Arc<dyn Fn(String) + Send + Sync>,
    active_section: SettingsSection,
    pub(super) installed_fonts: Vec<String>,
}

impl SettingsView {
    pub fn new(
        config: Arc<RwLock<AppConfig>>,
        metrics: Arc<RwLock<SharedMetrics>>,
        plugin_host: Arc<PluginHost>,
        on_config_changed: Arc<dyn Fn() + Send + Sync>,
        on_open_plugin_config: Arc<dyn Fn(String) + Send + Sync>,
    ) -> Self {
        Self {
            config,
            metrics,
            plugin_host,
            on_config_changed,
            on_open_plugin_config,
            active_section: SettingsSection::Metrics,
            installed_fonts: list_installed_fonts(),
        }
    }

    pub(super) fn mutate_config(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut AppConfig)) {
        let cfg_clone = {
            let mut cfg = self.config.write();
            f(&mut cfg);
            let _ = cfg.save();
            cfg.clone()
        };
        self.plugin_host.sync_with_config(&cfg_clone);
        (self.on_config_changed)();
        cx.notify();
    }
}

pub(super) fn seg_btn(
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

pub(super) fn setting_row(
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
        let palette = resolve_palette(cfg.theme_mode, 1.0);
        let enabled_plugin_count = self.plugin_host.ui_snapshot().active_bar_metrics.len();
        let enabled_count = (cfg.enabled_metrics().len() + enabled_plugin_count).to_string();

        let nav_items = [
            SettingsSection::Metrics,
            SettingsSection::Appearance,
            SettingsSection::Hardware,
            SettingsSection::Plugins,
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
            SettingsSection::Metrics => self.render_metrics(&cfg, lang, &palette, cx),
            SettingsSection::Appearance => self.render_appearance(&cfg, lang, &palette, cx),
            SettingsSection::Hardware => self.render_hardware(&cfg, lang, &palette, cx),
            SettingsSection::Plugins => self.render_plugins(lang, &palette, cx),
            SettingsSection::System => self.render_system(&cfg, lang, &palette, cx),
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
                                    .hover(|s| s.bg(rgba(0xEF4444FF)).text_color(rgba(0xFFFFFFFF)))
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
