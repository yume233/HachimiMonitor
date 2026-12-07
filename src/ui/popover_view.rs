use crate::config::{AppConfig, MetricItemConfig, MetricKind, NetworkUnit};
use crate::i18n::tr;
use crate::metrics::SharedMetrics;
use crate::metrics::model::{
    MetricsHistory, MetricsSnapshot, RingSeries, format_bytes_human, format_link_speed,
    format_speed,
};
use crate::plugins::{PluginHost, ResolvedPopoverCard};
use crate::ui::logo::app_logo_image;
use crate::ui::theme::{Palette, heat_ramp_color, resolve_palette};
use gpui::{Context, FontWeight, Hsla, MouseButton, Window, div, img, prelude::*, px, relative};
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const POPOVER_WIDTH: f32 = 444.0;
pub const POPOVER_HEIGHT: f32 = 508.0;

pub fn desired_popover_height(cards: &[ResolvedPopoverCard]) -> f32 {
    if cards.is_empty() {
        return POPOVER_HEIGHT;
    }
    let has_actions = cards.iter().any(|c| !c.card.actions.is_empty());
    let row_h = if has_actions { 142.0 } else { 114.0 };
    let rows = cards.len().div_ceil(2).min(3) as f32;
    (POPOVER_HEIGHT + 24.0 + rows * row_h).min(880.0)
}

const ENTER_DURATION_MS: f32 = 260.0;
const STAGGER_TOTAL_MS: f32 = 380.0;
const VALUE_ANIM_DURATION: Duration = Duration::from_millis(240);

const SPARKLINE_BARS: usize = 32;

#[derive(Clone, Default)]
struct PluginCardAnimState {
    progress: f32,
    heat: f32,
    history: RingSeries,
}

pub struct PopoverView {
    pub config: Arc<RwLock<AppConfig>>,
    pub metrics: Arc<RwLock<SharedMetrics>>,
    pub plugin_host: Arc<PluginHost>,
    pub on_open_settings: Arc<dyn Fn() + Send + Sync>,
    pub on_close: Arc<dyn Fn() + Send + Sync>,
    pub on_plugin_action: Arc<dyn Fn(String, String, String) + Send + Sync>,
    pub is_top_taskbar: bool,
    pub opened_instant: Instant,
    enter_start: Option<Instant>,
    anim_from: MetricsSnapshot,
    anim_to: MetricsSnapshot,
    hist_from: MetricsHistory,
    hist_to: MetricsHistory,
    anim_start: Instant,
    last_seq: u64,
    plugin_from: BTreeMap<String, PluginCardAnimState>,
    plugin_to: BTreeMap<String, PluginCardAnimState>,
    plugin_anim_start: Instant,
    last_plugin_seq: u64,
}

impl PopoverView {
    pub fn new(
        config: Arc<RwLock<AppConfig>>,
        metrics: Arc<RwLock<SharedMetrics>>,
        plugin_host: Arc<PluginHost>,
        on_open_settings: Arc<dyn Fn() + Send + Sync>,
        on_close: Arc<dyn Fn() + Send + Sync>,
        on_plugin_action: Arc<dyn Fn(String, String, String) + Send + Sync>,
    ) -> Self {
        let (initial, init_hist) = {
            let guard = metrics.read();
            (guard.snapshot.clone(), guard.history.clone())
        };
        Self {
            config,
            metrics,
            plugin_host,
            on_open_settings,
            on_close,
            on_plugin_action,
            is_top_taskbar: false,
            opened_instant: Instant::now(),
            enter_start: None,
            anim_from: initial.clone(),
            anim_to: initial,
            hist_from: init_hist.clone(),
            hist_to: init_hist,
            anim_start: Instant::now() - VALUE_ANIM_DURATION,
            last_seq: 0,
            plugin_from: BTreeMap::new(),
            plugin_to: BTreeMap::new(),
            plugin_anim_start: Instant::now() - VALUE_ANIM_DURATION,
            last_plugin_seq: 0,
        }
    }

    fn ease_out_cubic(t: f32) -> f32 {
        let inv = 1.0 - t.clamp(0.0, 1.0);
        1.0 - inv * inv * inv
    }

    fn ease_out_quart(t: f32) -> f32 {
        let inv = 1.0 - t.clamp(0.0, 1.0);
        1.0 - inv * inv * inv * inv
    }

    fn animated_state(&mut self, smooth: bool) -> (MetricsSnapshot, f32, bool) {
        let (latest_seq, latest_snap, latest_hist) = {
            let guard = self.metrics.read();
            (guard.seq, guard.snapshot.clone(), guard.history.clone())
        };

        if !smooth {
            self.last_seq = latest_seq;
            self.anim_from = latest_snap.clone();
            self.anim_to = latest_snap.clone();
            self.hist_from = latest_hist.clone();
            self.hist_to = latest_hist;
            return (latest_snap, 1.0, false);
        }

        if latest_seq != self.last_seq {
            let prev_t = Self::ease_out_quart(
                self.anim_start.elapsed().as_secs_f32() / VALUE_ANIM_DURATION.as_secs_f32(),
            );
            let current = if self.last_seq == 0 {
                latest_snap.clone()
            } else {
                self.anim_from.lerp(&self.anim_to, prev_t)
            };
            self.anim_from = current;
            self.anim_to = latest_snap;
            self.hist_from = if self.last_seq == 0 {
                latest_hist.clone()
            } else {
                self.hist_to.clone()
            };
            self.hist_to = latest_hist;
            self.anim_start = Instant::now();
            self.last_seq = latest_seq;
        }

        let raw_t = (self.anim_start.elapsed().as_secs_f32() / VALUE_ANIM_DURATION.as_secs_f32())
            .clamp(0.0, 1.0);
        let eased = Self::ease_out_quart(raw_t);
        (
            self.anim_from.lerp(&self.anim_to, eased),
            eased,
            raw_t < 1.0,
        )
    }

    fn animated_plugin_state(&mut self, smooth: bool) -> (Vec<ResolvedPopoverCard>, f32, bool) {
        let plug_snap = self.plugin_host.ui_snapshot();
        let cards = plug_snap.active_popover_cards;
        let latest_seq = plug_snap.seq;

        let build_map = |list: &[ResolvedPopoverCard]| -> BTreeMap<String, PluginCardAnimState> {
            list.iter()
                .map(|c| {
                    let key = format!("{}:{}", c.plugin_id, c.card.id);
                    (
                        key,
                        PluginCardAnimState {
                            progress: c.card.progress.unwrap_or(0.0),
                            heat: c.card.heat,
                            history: c.history.clone(),
                        },
                    )
                })
                .collect()
        };

        if !smooth || cards.is_empty() {
            let m = build_map(&cards);
            self.last_plugin_seq = latest_seq;
            self.plugin_from = m.clone();
            self.plugin_to = m;
            return (cards, 1.0, false);
        }

        if latest_seq != self.last_plugin_seq {
            let prev_t = Self::ease_out_quart(
                self.plugin_anim_start.elapsed().as_secs_f32() / VALUE_ANIM_DURATION.as_secs_f32(),
            );
            let next_to = build_map(&cards);
            let mut next_from = BTreeMap::new();
            for (k, target) in &next_to {
                if self.last_plugin_seq == 0 {
                    next_from.insert(k.clone(), target.clone());
                } else if let Some(prev_to) = self.plugin_to.get(k) {
                    let prev_from = self.plugin_from.get(k).unwrap_or(prev_to);
                    next_from.insert(
                        k.clone(),
                        PluginCardAnimState {
                            progress: prev_from.progress
                                + (prev_to.progress - prev_from.progress) * prev_t,
                            heat: prev_from.heat + (prev_to.heat - prev_from.heat) * prev_t,
                            history: prev_to.history.clone(),
                        },
                    );
                } else {
                    next_from.insert(k.clone(), target.clone());
                }
            }
            self.plugin_from = next_from;
            self.plugin_to = next_to;
            self.plugin_anim_start = Instant::now();
            self.last_plugin_seq = latest_seq;
        }

        let raw_t = (self.plugin_anim_start.elapsed().as_secs_f32()
            / VALUE_ANIM_DURATION.as_secs_f32())
        .clamp(0.0, 1.0);
        let eased = Self::ease_out_quart(raw_t);
        (cards, eased, raw_t < 1.0)
    }
}

fn normalized_bars(series: &RingSeries, max_floor: f32) -> [f32; SPARKLINE_BARS] {
    let mut out = [0.0f32; SPARKLINE_BARS];
    let max_val = series.max_value(max_floor).max(1.0);
    let raw: Vec<f32> = series.iter().collect();
    let take = raw.len().min(SPARKLINE_BARS);
    let src_start = raw.len() - take;
    let dst_start = SPARKLINE_BARS - take;
    for i in 0..take {
        out[dst_start + i] = (raw[src_start + i] / max_val).clamp(0.0, 1.0);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_bento_card(
    title: &str,
    headline: String,
    meta_line: String,
    progress_ratio: f32,
    series_from: &RingSeries,
    series_to: &RingSeries,
    bar_lerp_t: f32,
    enter_scale: f32,
    max_floor: f32,
    headline_color: Hsla,
    bar_accent: Hsla,
    font_family: &str,
    palette: &Palette,
) -> impl IntoElement {
    let from_bars = normalized_bars(series_from, max_floor);
    let to_bars = normalized_bars(series_to, max_floor);

    let mut chart = div()
        .h(px(28.0))
        .w_full()
        .flex()
        .flex_row()
        .items_end()
        .gap(px(2.0))
        .mt(px(8.0));

    for i in 0..SPARKLINE_BARS {
        let v = (from_bars[i] + (to_bars[i] - from_bars[i]) * bar_lerp_t) * enter_scale;
        let is_empty = to_bars[i] <= 0.0001 && from_bars[i] <= 0.0001;
        let h_px = if is_empty {
            2.0
        } else {
            (v.clamp(0.05, 1.0) * 26.0).max(2.0)
        };
        let color = if is_empty {
            palette.divider
        } else {
            bar_accent
        };
        chart = chart.child(div().flex_1().h(px(h_px)).rounded(px(1.5)).bg(color));
    }

    let pct_fill = progress_ratio.clamp(0.02, 1.0);

    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .p(px(11.0))
        .rounded(px(10.0))
        .bg(palette.panel_card)
        .border_1()
        .border_color(palette.panel_border)
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .justify_between()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.panel_muted)
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_size(px(14.5))
                        .font_family(font_family.to_string())
                        .font_weight(FontWeight::BOLD)
                        .text_color(headline_color)
                        .whitespace_nowrap()
                        .child(headline),
                ),
        )
        .child(
            // Smooth VSync-animated thermal progress meter
            div()
                .mt(px(6.0))
                .h(px(3.0))
                .w_full()
                .rounded(px(2.0))
                .bg(palette.divider)
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(relative(pct_fill))
                        .rounded(px(2.0))
                        .bg(headline_color),
                ),
        )
        .child(
            div()
                .mt(px(6.0))
                .text_size(px(10.5))
                .text_color(palette.panel_muted)
                .whitespace_nowrap()
                .overflow_hidden()
                .child(meta_line),
        )
        .child(chart)
}

impl Render for PopoverView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = self.config.read().clone();
        let (snap, bar_lerp_t, values_animating) = self.animated_state(cfg.smooth_animation);
        let (plugin_cards, plug_lerp_t, plugin_animating) =
            self.animated_plugin_state(cfg.smooth_animation);
        let palette = resolve_palette(cfg.theme_mode, 0.97);

        // Start entrance clock on the first actual rendered frame so frame 1 always starts at t = 0
        let start = *self.enter_start.get_or_insert_with(Instant::now);
        let elapsed_ms = start.elapsed().as_secs_f32() * 1000.0;
        let still_entering = elapsed_ms < STAGGER_TOTAL_MS;

        if still_entering || values_animating || plugin_animating {
            window.request_animation_frame();
        }

        let stage = |delay_ms: f32| -> f32 {
            let raw = ((elapsed_ms - delay_ms) / ENTER_DURATION_MS).clamp(0.0, 1.0);
            Self::ease_out_cubic(raw)
        };

        let shell_p = stage(0.0);
        let row1_p = stage(30.0);
        let row2_p = stage(60.0);
        let proc_p = stage(90.0);
        let plug_p = stage(120.0);

        // Origin-aware directional slide: slide gently down from top taskbar or gently up from bottom taskbar
        let shell_slide = (1.0 - shell_p) * 16.0;
        let (outer_pt, outer_pb) = if self.is_top_taskbar {
            (0.0, shell_slide)
        } else {
            (shell_slide, 0.0)
        };
        let row1_offset = (1.0 - row1_p) * 8.0;
        let row2_offset = (1.0 - row2_p) * 8.0;
        let proc_offset = (1.0 - proc_p) * 8.0;
        let plug_offset = (1.0 - plug_p) * 8.0;

        let on_settings = self.on_open_settings.clone();
        let on_close = self.on_close.clone();

        let item_or_default = |kind: MetricKind| -> MetricItemConfig {
            cfg.metrics
                .iter()
                .find(|m| m.kind == kind)
                .cloned()
                .unwrap_or(MetricItemConfig {
                    kind,
                    enabled: true,
                    warn_threshold: None,
                    crit_threshold: None,
                })
        };

        let cpu_color = heat_ramp_color(
            &palette,
            snap.heat_ratio(MetricKind::CpuUsage, &item_or_default(MetricKind::CpuUsage)),
        );
        let ram_color = heat_ramp_color(
            &palette,
            snap.heat_ratio(MetricKind::RamUsage, &item_or_default(MetricKind::RamUsage)),
        );
        let gpu_heat = snap
            .heat_ratio(MetricKind::GpuUsage, &item_or_default(MetricKind::GpuUsage))
            .max(snap.heat_ratio(MetricKind::GpuTemp, &item_or_default(MetricKind::GpuTemp)));
        let gpu_color = heat_ramp_color(&palette, gpu_heat);
        let net_heat = snap
            .heat_ratio(MetricKind::NetDown, &item_or_default(MetricKind::NetDown))
            .max(snap.heat_ratio(MetricKind::NetUp, &item_or_default(MetricKind::NetUp)));
        let net_color = heat_ramp_color(&palette, net_heat);

        let lang = cfg.language.as_str();
        let cpu_meta = match (snap.cpu_freq_ghz, snap.cpu_temp_c) {
            (Some(f), Some(t)) => format!("{f:.2} GHz · {t:.0}°C"),
            (Some(f), None) => format!("{f:.2} GHz"),
            (None, Some(t)) => format!("{t:.0}°C"),
            (None, None) => tr(lang, "pop_cpu_idle"),
        };

        let ram_meta = format!("{:.1} / {:.1} GB", snap.ram_used_gb, snap.ram_total_gb);

        let gpu_pct = snap.gpu_usage_pct.unwrap_or(0.0);
        let gpu_head = snap
            .gpu_usage_pct
            .map(|u| format!("{u:.0}%"))
            .unwrap_or_else(|| "--".to_string());
        let mut gpu_parts = Vec::new();
        if let Some(t) = snap.gpu_temp_c {
            gpu_parts.push(format!("{t:.0}°C"));
        }
        if let Some(w) = snap.gpu_power_w {
            gpu_parts.push(format!("{w:.0}W"));
        }
        if let Some(fan) = snap.gpu_fan_pct {
            gpu_parts.push(format!("{}{fan}%", tr(lang, "pop_fan_short")));
        }
        if let (Some(u), Some(tot)) = (snap.gpu_mem_used_mb, snap.gpu_mem_total_mb) {
            gpu_parts.push(format!("{:.1}/{:.0}G", u / 1024.0, tot / 1024.0));
        }
        let gpu_meta = if gpu_parts.is_empty() {
            snap.gpu_name.clone()
        } else {
            gpu_parts.join(" · ")
        };

        let link_bps = snap.net_link_rx_bps.max(snap.net_link_tx_bps);
        let link_str = format_link_speed(link_bps);
        let net_ratio = if link_bps > 0 {
            ((snap.net_down_bps.max(snap.net_up_bps) * 8.0) / link_bps as f64) as f32
        } else {
            0.0
        };
        let net_head = format!(
            "↓{}",
            format_speed(snap.net_down_bps, cfg.network_unit).trim()
        );
        let net_meta = format!(
            "↑{} · {} · {} {}",
            format_speed(snap.net_up_bps, cfg.network_unit).trim(),
            link_str,
            tr(lang, "pop_total_down"),
            format_bytes_human(snap.net_total_recv_bytes),
        );

        let font = cfg.font_family.as_str();

        let mut procs_box = div()
            .w_full()
            .p(px(11.0))
            .rounded(px(10.0))
            .bg(palette.panel_card)
            .border_1()
            .border_color(palette.panel_border)
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .pb(px(3.0))
                    .border_b_1()
                    .border_color(palette.divider)
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.panel_muted)
                            .child(tr(lang, "pop_top_procs")),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_family(font.to_string())
                            .text_color(palette.panel_muted)
                            .child(format!(
                                "{} R:{} W:{} · {} {}",
                                tr(lang, "pop_disk_short"),
                                format_speed(snap.disk_read_bps, NetworkUnit::BytesPerSec).trim(),
                                format_speed(snap.disk_write_bps, NetworkUnit::BytesPerSec).trim(),
                                tr(lang, "pop_total_up"),
                                format_bytes_human(snap.net_total_sent_bytes),
                            )),
                    ),
            );

        if snap.top_processes.is_empty() {
            procs_box = procs_box.child(
                div()
                    .py(px(4.0))
                    .text_size(px(11.0))
                    .text_color(palette.panel_muted)
                    .child(tr(lang, "pop_loading_procs")),
            );
        } else {
            for p in &snap.top_processes {
                procs_box = procs_box.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .text_size(px(11.5))
                        .font_family(font.to_string())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_color(palette.panel_text)
                                .child(format!("{} ({})", p.name, p.pid)),
                        )
                        .child(
                            div()
                                .text_color(palette.panel_muted)
                                .whitespace_nowrap()
                                .child(format!("{:.0} MB", p.mem_mb)),
                        ),
                );
            }
        }

        div()
            .size_full()
            .pt(px(outer_pt))
            .pb(px(outer_pb))
            .opacity(shell_p)
            .child(
                div()
                    .w_full()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(palette.panel_bg)
                    .border_1()
                    .border_color(palette.panel_border)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        // Top header bar
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(9.0))
                                    .child(img(app_logo_image()).size(px(30.0)).rounded_full())
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .text_size(px(14.0))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(palette.panel_text)
                                                    .child("HachimiMonitor"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(palette.panel_muted)
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .child(format!(
                                                        "{} · {} {}",
                                                        snap.gpu_name,
                                                        tr(lang, "pop_link_short"),
                                                        link_str
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .id("pop-btn-settings")
                                            .px(px(11.0))
                                            .py(px(5.0))
                                            .rounded(px(7.0))
                                            .bg(palette.panel_card)
                                            .border_1()
                                            .border_color(palette.panel_border)
                                            .hover(|s| {
                                                s.bg(palette.panel_card_hover)
                                                    .border_color(palette.panel_border_hover)
                                            })
                                            .text_color(palette.panel_text)
                                            .text_size(px(11.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .cursor_pointer()
                                            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                                (on_settings)();
                                            })
                                            .child(tr(lang, "pop_settings")),
                                    )
                                    .child(
                                        div()
                                            .id("pop-btn-close")
                                            .px(px(8.0))
                                            .py(px(5.0))
                                            .rounded(px(7.0))
                                            .bg(palette.panel_card)
                                            .border_1()
                                            .border_color(palette.panel_border)
                                            .hover(|s| {
                                                s.bg(palette.panel_card_hover)
                                                    .border_color(palette.panel_border_hover)
                                            })
                                            .text_color(palette.panel_muted)
                                            .text_size(px(11.5))
                                            .cursor_pointer()
                                            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                                (on_close)();
                                            })
                                            .child("✕"),
                                    ),
                            ),
                    )
                    .child(
                        // Row 1: CPU + RAM (staggered entrance)
                        div()
                            .w_full()
                            .mt(px(row1_offset))
                            .opacity(row1_p)
                            .flex()
                            .flex_row()
                            .gap(px(10.0))
                            .child(render_bento_card(
                                &tr(lang, "pop_cpu"),
                                format!("{:.0}%", snap.cpu_usage_pct),
                                cpu_meta,
                                snap.cpu_usage_pct / 100.0,
                                &self.hist_from.cpu,
                                &self.hist_to.cpu,
                                bar_lerp_t,
                                row1_p,
                                100.0,
                                cpu_color,
                                palette.cpu_accent,
                                font,
                                &palette,
                            ))
                            .child(render_bento_card(
                                &tr(lang, "pop_ram"),
                                format!("{:.0}%", snap.ram_usage_pct),
                                ram_meta,
                                snap.ram_usage_pct / 100.0,
                                &self.hist_from.ram,
                                &self.hist_to.ram,
                                bar_lerp_t,
                                row1_p,
                                100.0,
                                ram_color,
                                palette.ram_accent,
                                font,
                                &palette,
                            )),
                    )
                    .child(
                        // Row 2: GPU + Network (staggered entrance)
                        div()
                            .w_full()
                            .mt(px(row2_offset))
                            .opacity(row2_p)
                            .flex()
                            .flex_row()
                            .gap(px(10.0))
                            .child(render_bento_card(
                                &tr(lang, "pop_gpu"),
                                gpu_head,
                                gpu_meta,
                                gpu_pct / 100.0,
                                &self.hist_from.gpu,
                                &self.hist_to.gpu,
                                bar_lerp_t,
                                row2_p,
                                100.0,
                                gpu_color,
                                palette.gpu_accent,
                                font,
                                &palette,
                            ))
                            .child(render_bento_card(
                                &tr(lang, "pop_net"),
                                net_head,
                                net_meta,
                                net_ratio,
                                &self.hist_from.net_down_kbs,
                                &self.hist_to.net_down_kbs,
                                bar_lerp_t,
                                row2_p,
                                64.0,
                                net_color,
                                palette.net_down,
                                font,
                                &palette,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .mt(px(proc_offset))
                            .opacity(proc_p)
                            .child(procs_box),
                    )
                    .children({
                        if plugin_cards.is_empty() {
                            Vec::new()
                        } else {
                            vec![render_plugin_cards_section(
                                &plugin_cards,
                                &self.plugin_from,
                                &self.plugin_to,
                                plug_lerp_t,
                                plug_offset,
                                lang,
                                font,
                                plug_p,
                                &palette,
                                &self.on_plugin_action,
                            )]
                        }
                    }),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn render_plugin_cards_section(
    cards: &[ResolvedPopoverCard],
    from_map: &BTreeMap<String, PluginCardAnimState>,
    to_map: &BTreeMap<String, PluginCardAnimState>,
    lerp_t: f32,
    enter_offset: f32,
    lang: &str,
    font_family: &str,
    enter_scale: f32,
    palette: &Palette,
    on_plugin_action: &Arc<dyn Fn(String, String, String) + Send + Sync>,
) -> gpui::Div {
    let mut section = div()
        .w_full()
        .mt(px(enter_offset))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .opacity(enter_scale)
        .child(
            div()
                .px(px(2.0))
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(palette.panel_muted)
                .child(tr(lang, "pop_plugins_section")),
        );

    for (row_idx, row) in cards.chunks(2).enumerate() {
        let mut row_div = div().w_full().flex().flex_row().gap(px(10.0));
        for (col_idx, item) in row.iter().enumerate() {
            let key = format!("{}:{}", item.plugin_id, item.card.id);
            let from_st = from_map.get(&key);
            let to_st = to_map.get(&key);
            let target_prog = item.card.progress.unwrap_or(0.0);
            let progress = match from_st {
                Some(f) => f.progress + (target_prog - f.progress) * lerp_t,
                None => target_prog,
            };
            let heat = match from_st {
                Some(f) => f.heat + (item.card.heat - f.heat) * lerp_t,
                None => item.card.heat,
            };
            let series_from = from_st.map(|f| &f.history).unwrap_or(&item.history);
            let series_to = to_st.map(|t| &t.history).unwrap_or(&item.history);

            let headline_color = heat_ramp_color(palette, heat);
            let meta = if let Some(fb) = &item.feedback {
                fb.clone()
            } else if item.card.meta.is_empty() {
                item.plugin_name.clone()
            } else {
                item.card.meta.clone()
            };

            let base_card = render_bento_card(
                &item.card.title,
                item.card.headline.clone(),
                meta,
                progress,
                series_from,
                series_to,
                lerp_t,
                enter_scale,
                100.0,
                headline_color,
                palette.cpu_accent,
                font_family,
                palette,
            );

            if item.card.actions.is_empty() {
                row_div = row_div.child(base_card);
            } else {
                let mut actions_row = div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(5.0))
                    .pt(px(2.0));
                for (ai, act) in item.card.actions.iter().enumerate() {
                    let cb = on_plugin_action.clone();
                    let pid = item.plugin_id.clone();
                    let cid = item.card.id.clone();
                    let aid = act.id.clone();
                    let h_bg = palette.panel_card_hover;
                    let h_bd = palette.panel_border_hover;
                    actions_row = actions_row.child(
                        div()
                            .id(("pop-plug-act", row_idx * 100 + col_idx * 10 + ai))
                            .px(px(7.0))
                            .py(px(3.0))
                            .rounded(px(5.0))
                            .bg(palette.panel_bg)
                            .border_1()
                            .border_color(palette.panel_border)
                            .hover(move |s| s.bg(h_bg).border_color(h_bd))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.panel_text)
                            .cursor_pointer()
                            .whitespace_nowrap()
                            .on_mouse_down(MouseButton::Left, move |_, _, _| {
                                (cb)(pid.clone(), cid.clone(), aid.clone());
                            })
                            .child(act.label.clone()),
                    );
                }
                row_div = row_div.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(base_card)
                        .child(actions_row),
                );
            }
        }
        if row.len() == 1 {
            row_div = row_div.child(div().flex_1().min_w_0());
        }
        section = section.child(row_div);
    }

    section
}
