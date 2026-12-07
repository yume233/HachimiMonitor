use crate::config::{
    AnchorMode, AppConfig, BarTextEffect, BarVisualMode, LayoutMode, MetricItemConfig, MetricKind,
};
use crate::metrics::SharedMetrics;
use crate::metrics::model::MetricsSnapshot;
use crate::plugins::{PluginHost, ResolvedBarMetric};
use crate::ui::theme::{
    Palette, bar_text_effect_color, heat_ramp_color_from_base, progress_fill_color,
    resolve_bar_base_color, resolve_bar_base_hex, resolve_palette,
};
use gpui::{Context, FontWeight, Hsla, MouseButton, Window, div, prelude::*, px};
use parking_lot::RwLock;
use std::sync::Arc;
use std::time::{Duration, Instant};

// Sub-300ms snappy budget per Emil Kowalski's motion principles
const ANIM_DURATION: Duration = Duration::from_millis(240);

#[derive(Debug, Clone, Copy)]
pub enum BarAction {
    TogglePopover,
}

pub struct BarView {
    pub config: Arc<RwLock<AppConfig>>,
    pub metrics: Arc<RwLock<SharedMetrics>>,
    pub plugin_host: Arc<PluginHost>,
    pub on_action: Arc<dyn Fn(BarAction) + Send + Sync>,
    anim_from: MetricsSnapshot,
    anim_to: MetricsSnapshot,
    anim_start: Instant,
    last_seq: u64,
}

impl BarView {
    pub fn new(
        config: Arc<RwLock<AppConfig>>,
        metrics: Arc<RwLock<SharedMetrics>>,
        plugin_host: Arc<PluginHost>,
        on_action: Arc<dyn Fn(BarAction) + Send + Sync>,
    ) -> Self {
        let initial = metrics.read().snapshot.clone();
        Self {
            config,
            metrics,
            plugin_host,
            on_action,
            anim_from: initial.clone(),
            anim_to: initial,
            anim_start: Instant::now() - ANIM_DURATION,
            last_seq: 0,
        }
    }

    fn ease_out_quart(t: f32) -> f32 {
        let inv = 1.0 - t.clamp(0.0, 1.0);
        1.0 - inv * inv * inv * inv
    }

    fn current_display_snapshot(&mut self, smooth: bool) -> (MetricsSnapshot, bool) {
        let (latest_seq, latest_snap) = {
            let guard = self.metrics.read();
            (guard.seq, guard.snapshot.clone())
        };

        if !smooth {
            self.last_seq = latest_seq;
            self.anim_from = latest_snap.clone();
            self.anim_to = latest_snap.clone();
            return (latest_snap, false);
        }

        if latest_seq != self.last_seq {
            let prev_t = Self::ease_out_quart(
                self.anim_start.elapsed().as_secs_f32() / ANIM_DURATION.as_secs_f32(),
            );
            let current = if self.last_seq == 0 {
                latest_snap.clone()
            } else {
                self.anim_from.lerp(&self.anim_to, prev_t)
            };
            self.anim_from = current;
            self.anim_to = latest_snap;
            self.anim_start = Instant::now();
            self.last_seq = latest_seq;
        }

        let raw_t =
            (self.anim_start.elapsed().as_secs_f32() / ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = Self::ease_out_quart(raw_t);
        let display = self.anim_from.lerp(&self.anim_to, eased);
        (display, raw_t < 1.0)
    }
}

fn cell_estimated_width(kind: MetricKind, scale: f32) -> f32 {
    // Generous estimate so wide proportional/CJK fonts never clip at the window edges
    let base = match kind {
        MetricKind::NetUp | MetricKind::NetDown | MetricKind::DiskRead | MetricKind::DiskWrite => {
            66.0
        }
        _ => 74.0,
    };
    base * scale
}

fn plugin_cell_estimated_width(m: &ResolvedBarMetric, scale: f32) -> f32 {
    let chars = (m.metric.label.chars().count() + m.metric.value.chars().count() + 1) as f32;
    (chars * 7.6 + 10.0).clamp(58.0, 140.0) * scale
}

enum BarCellSpec {
    Builtin(MetricItemConfig),
    Plugin(ResolvedBarMetric),
}

fn ordered_bar_cells(cfg: &AppConfig, plugin_metrics: &[ResolvedBarMetric]) -> Vec<BarCellSpec> {
    let plugin_keys: Vec<String> = plugin_metrics
        .iter()
        .map(|pm| AppConfig::plugin_metric_key(&pm.plugin_id, &pm.metric.id))
        .collect();
    let order = cfg.resolved_metric_order(&plugin_keys);
    let mut cells = Vec::with_capacity(cfg.metrics.len() + plugin_metrics.len());

    for key in order {
        if let Some(item) = cfg
            .metrics
            .iter()
            .find(|m| m.enabled && m.kind.order_key() == key)
        {
            cells.push(BarCellSpec::Builtin(item.clone()));
        } else if let Some(pm) = plugin_metrics
            .iter()
            .find(|pm| AppConfig::plugin_metric_key(&pm.plugin_id, &pm.metric.id) == key)
        {
            cells.push(BarCellSpec::Plugin(pm.clone()));
        }
    }
    cells
}

/// Computes desired logical (width, height) in DIPs for the taskbar overlay.
pub fn desired_bar_logical_size(
    cfg: &AppConfig,
    plugin_metrics: &[ResolvedBarMetric],
) -> (f32, f32) {
    let cells = ordered_bar_cells(cfg, plugin_metrics);
    let scale = (cfg.font_size / 11.5).clamp(0.8, 1.4);
    let cell_widths: Vec<f32> = cells
        .iter()
        .map(|c| match c {
            BarCellSpec::Builtin(m) => cell_estimated_width(m.kind, scale),
            BarCellSpec::Plugin(pm) => plugin_cell_estimated_width(pm, scale),
        })
        .collect();

    if cell_widths.is_empty() {
        return (130.0, 36.0);
    }
    let col_gap = 10.0 * scale;
    let horiz_pad = 24.0 * scale;

    match cfg.layout_mode {
        LayoutMode::DualRow => {
            let mut total_w = horiz_pad;
            for (idx, chunk) in cell_widths.chunks(2).enumerate() {
                if idx > 0 {
                    total_w += col_gap;
                }
                let col_w = chunk.iter().copied().fold(0.0f32, f32::max);
                total_w += col_w;
            }
            let h = (38.0 * scale).clamp(32.0, 46.0);
            (total_w.clamp(84.0, 980.0), h)
        }
        LayoutMode::SingleRow => {
            let mut total_w = horiz_pad;
            for (idx, w) in cell_widths.iter().enumerate() {
                if idx > 0 {
                    total_w += col_gap;
                }
                total_w += *w;
            }
            let h = (32.0 * scale).clamp(26.0, 42.0);
            (total_w.clamp(84.0, 1200.0), h)
        }
    }
}

fn builtin_percentage_ratio(kind: MetricKind, snap: &MetricsSnapshot) -> Option<f32> {
    match kind {
        MetricKind::CpuUsage => Some((snap.cpu_usage_pct / 100.0).clamp(0.0, 1.0)),
        MetricKind::RamUsage => Some((snap.ram_usage_pct / 100.0).clamp(0.0, 1.0)),
        MetricKind::GpuUsage => snap.gpu_usage_pct.map(|v| (v / 100.0).clamp(0.0, 1.0)),
        MetricKind::GpuMem => snap.gpu_mem_pct.map(|v| (v / 100.0).clamp(0.0, 1.0)),
        _ => None,
    }
}

fn plugin_percentage_ratio(value: &str) -> Option<f32> {
    let raw = value.trim().strip_suffix('%')?;
    let parsed: f32 = raw.trim().parse().ok()?;
    if parsed.is_finite() {
        Some((parsed / 100.0).clamp(0.0, 1.0))
    } else {
        None
    }
}

fn styled_bar_text(
    text: String,
    color: Hsla,
    weight: FontWeight,
    effect: BarTextEffect,
    effect_color: Hsla,
) -> gpui::Div {
    match effect {
        BarTextEffect::None => div().font_weight(weight).text_color(color).child(text),
        BarTextEffect::Shadow => div()
            .relative()
            .font_weight(weight)
            .child(
                div()
                    .absolute()
                    .left(px(1.0))
                    .top(px(1.0))
                    .text_color(effect_color)
                    .child(text.clone()),
            )
            .child(div().relative().text_color(color).child(text)),
        BarTextEffect::Outline => div()
            .relative()
            .font_weight(weight)
            .child(
                div()
                    .absolute()
                    .left(px(-1.0))
                    .top(px(0.0))
                    .text_color(effect_color)
                    .child(text.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(1.0))
                    .top(px(0.0))
                    .text_color(effect_color)
                    .child(text.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(-1.0))
                    .text_color(effect_color)
                    .child(text.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(1.0))
                    .text_color(effect_color)
                    .child(text.clone()),
            )
            .child(div().relative().text_color(color).child(text)),
    }
}

#[allow(clippy::too_many_arguments)]
fn render_bar_cell_inner(
    label: String,
    value: String,
    heat: f32,
    pct_ratio: Option<f32>,
    val_min_w: f32,
    cfg: &AppConfig,
    palette: &Palette,
) -> impl IntoElement {
    let base_hex = resolve_bar_base_hex(palette, cfg.bar_text_color.as_deref());
    let base_color = resolve_bar_base_color(palette, cfg.bar_text_color.as_deref());
    let effect_color = bar_text_effect_color(palette);
    let font_sz = px(cfg.font_size);
    let scale = (cfg.font_size / 11.5).clamp(0.8, 1.4);

    let (lbl_color, val_color, bg_fill) = match cfg.bar_visual_mode {
        BarVisualMode::TextHeat => {
            let vc = heat_ramp_color_from_base(palette, base_hex, heat);
            let lc = if heat > 0.55 {
                heat_ramp_color_from_base(palette, base_hex, (heat - 0.35).clamp(0.0, 1.0))
            } else if cfg.bar_text_color.is_some() {
                base_color
            } else {
                palette.label_text
            };
            (lc, vc, None)
        }
        BarVisualMode::ProgressBar => {
            let fill = pct_ratio.map(|ratio| (ratio, progress_fill_color(palette, ratio)));
            (base_color, base_color, fill)
        }
    };

    let mut container = div()
        .relative()
        .overflow_hidden()
        .px(px(2.0 * scale))
        .text_size(font_sz)
        .line_height(px(cfg.font_size * 1.2))
        .font_family(cfg.font_family.clone())
        .whitespace_nowrap();

    // Sharp square semi-transparent progress bar behind percentage metrics only
    if let Some((ratio, fill_color)) = bg_fill
        && ratio > 0.005
    {
        container = container.child(
            div()
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .w(gpui::relative(ratio))
                .bg(fill_color),
        );
    }

    container.child(
        div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .justify_start()
            .gap(px(4.0 * scale))
            .child(
                styled_bar_text(
                    label,
                    lbl_color,
                    FontWeight::SEMIBOLD,
                    cfg.bar_text_effect,
                    effect_color,
                )
                .flex_shrink_0(),
            )
            .child(
                styled_bar_text(
                    value,
                    val_color,
                    FontWeight::MEDIUM,
                    cfg.bar_text_effect,
                    effect_color,
                )
                .flex_shrink_0()
                .min_w(px(val_min_w)),
            ),
    )
}

fn render_plugin_cell(
    pm: &ResolvedBarMetric,
    cfg: &AppConfig,
    palette: &Palette,
) -> impl IntoElement {
    let heat = pm.metric.heat.clamp(0.0, 1.0);
    // Prefer explicit SDK `progress`, falling back to parsing trailing `%` for legacy plugins.
    let pct_ratio = pm
        .metric
        .progress
        .map(|p| p.clamp(0.0, 1.0))
        .or_else(|| plugin_percentage_ratio(&pm.metric.value));
    let scale = (cfg.font_size / 11.5).clamp(0.8, 1.4);
    render_bar_cell_inner(
        pm.metric.label.clone(),
        pm.metric.value.clone(),
        heat,
        pct_ratio,
        34.0 * scale,
        cfg,
        palette,
    )
}

fn render_metric_cell(
    item: &MetricItemConfig,
    snap: &MetricsSnapshot,
    cfg: &AppConfig,
    palette: &Palette,
) -> impl IntoElement {
    let val_str = snap.format_compact(item.kind, cfg.network_unit);
    let heat = snap.heat_ratio(item.kind, item);
    let pct_ratio = builtin_percentage_ratio(item.kind, snap);
    let scale = (cfg.font_size / 11.5).clamp(0.8, 1.4);
    let val_min_w = match item.kind {
        MetricKind::NetUp | MetricKind::NetDown | MetricKind::DiskRead | MetricKind::DiskWrite => {
            40.0 * scale
        }
        // Reserve full 4-character width (e.g. "100%", "100°C", "350W", "4.3G") so hitting 100% never shifts neighbors
        _ => 34.0 * scale,
    };
    render_bar_cell_inner(
        item.kind.short_label().to_string(),
        val_str,
        heat,
        pct_ratio,
        val_min_w,
        cfg,
        palette,
    )
}

impl Render for BarView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = self.config.read().clone();
        let (snap, animating) = self.current_display_snapshot(cfg.smooth_animation);
        if animating {
            // Syncs smoothly with the display's native VSync refresh rate (60/120/144/240Hz+)
            // and automatically stops when the 380ms transition settles (0% idle GPU).
            window.request_animation_frame();
        }

        // Taskbar monitor text always follows the actual Windows taskbar theme,
        // never turning dark-on-dark when the user switches the app UI to Light mode.
        let palette = resolve_palette(crate::config::ThemeMode::System, cfg.bg_opacity);
        let plugin_metrics = self.plugin_host.ui_snapshot().active_bar_metrics;
        let cells = ordered_bar_cells(&cfg, &plugin_metrics);
        let scale = (cfg.font_size / 11.5).clamp(0.8, 1.4);

        let on_action_left = self.on_action.clone();

        let v_shift = (5.0 + cfg.taskbar_offset_y as f32).clamp(-8.0, 16.0);
        let mut root = div()
            .id("syspulse-bar-root")
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .pt(px(v_shift.max(0.0)))
            .pb(px((-v_shift).max(0.0)))
            .bg(palette.bar_bg)
            .on_mouse_down(MouseButton::Left, move |_ev, _window, _cx| {
                (on_action_left)(BarAction::TogglePopover);
            });

        root = match cfg.anchor_mode {
            AnchorMode::TaskbarTrayLeft => root.justify_end().pl(px(8.0 * scale)).pr(px(4.0)),
            AnchorMode::TaskbarLeft => root.justify_start().pl(px(4.0)).pr(px(8.0 * scale)),
            AnchorMode::Floating { .. } => root.justify_center().px(px(8.0 * scale)),
        };

        if cells.is_empty() {
            return root.child(
                div()
                    .text_size(px(cfg.font_size))
                    .text_color(palette.label_text)
                    .child("HachimiMonitor"),
            );
        }

        match cfg.layout_mode {
            LayoutMode::DualRow => {
                root = root.gap(px(10.0 * scale));
                for chunk in cells.chunks(2) {
                    let mut col = div().flex().flex_col().justify_center().gap(px(1.5));
                    for item in chunk {
                        match item {
                            BarCellSpec::Builtin(b) => {
                                col = col.child(render_metric_cell(b, &snap, &cfg, &palette));
                            }
                            BarCellSpec::Plugin(p) => {
                                col = col.child(render_plugin_cell(p, &cfg, &palette));
                            }
                        }
                    }
                    root = root.child(col);
                }
            }
            LayoutMode::SingleRow => {
                root = root.gap(px(10.0 * scale));
                for item in &cells {
                    match item {
                        BarCellSpec::Builtin(b) => {
                            root = root.child(render_metric_cell(b, &snap, &cfg, &palette));
                        }
                        BarCellSpec::Plugin(p) => {
                            root = root.child(render_plugin_cell(p, &cfg, &palette));
                        }
                    }
                }
            }
        }

        root
    }
}
