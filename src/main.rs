#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod i18n;
mod metrics;
mod platform;
mod plugins;
mod ui;

use crate::config::AppConfig;
use crate::metrics::{SharedMetrics, spawn_collector_thread};
use crate::platform::single_instance::SingleInstanceGuard;
use crate::platform::taskbar::{
    BAR_WINDOW_TITLE, POPOVER_WINDOW_TITLE, PhysicalRect, attach_owner_to_taskbar,
    compute_bar_rect, configure_overlay_window_style, configure_popover_window_style,
    find_window_by_title, get_taskbar_hwnd_raw, is_fullscreen_app_active, position_overlay_window,
    position_popover_near_bar,
};
use crate::platform::tray::{TrayEvent, spawn_tray_thread};
use crate::plugins::PluginHost;
use crate::ui::bar_view::{BarAction, BarView, desired_bar_logical_size};
use crate::ui::plugin_config_view::PluginConfigView;
use crate::ui::popover_view::{POPOVER_WIDTH, PopoverView, desired_popover_height};
use crate::ui::settings::SettingsView;
use gpui::{
    App, Application, Bounds, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowHandle, WindowKind, WindowOptions, prelude::*, px, size,
};
use parking_lot::RwLock;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Debug, Clone)]
enum AppCommand {
    MetricsUpdated,
    ConfigChanged,
    OpenSettings,
    OpenPluginConfig(String),
    PluginCardAction {
        plugin_id: String,
        card_id: String,
        action_id: String,
    },
    TogglePopover,
    ClosePopover,
    Tray(TrayEvent),
}

fn open_settings_window(
    cx: &mut App,
    config: Arc<RwLock<AppConfig>>,
    metrics: Arc<RwLock<SharedMetrics>>,
    plugin_host: Arc<PluginHost>,
    cmd_tx: async_channel::Sender<AppCommand>,
) -> Option<WindowHandle<SettingsView>> {
    let bounds = Bounds::centered(None, size(px(680.0), px(570.0)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Opaque,
            kind: WindowKind::Normal,
            is_movable: true,
            is_resizable: true,
            focus: true,
            show: true,
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title("HachimiMonitor 设置");
            let tx_cfg = cmd_tx.clone();
            let tx_plug = cmd_tx.clone();
            cx.new(move |_| {
                SettingsView::new(
                    config,
                    metrics,
                    plugin_host,
                    Arc::new(move || {
                        let _ = tx_cfg.try_send(AppCommand::ConfigChanged);
                    }),
                    Arc::new(move |plugin_id| {
                        let _ = tx_plug.try_send(AppCommand::OpenPluginConfig(plugin_id));
                    }),
                )
            })
        },
    )
    .ok()
}

fn open_plugin_config_window(
    cx: &mut App,
    config: Arc<RwLock<AppConfig>>,
    plugin_host: Arc<PluginHost>,
    plugin_id: String,
) -> Option<WindowHandle<PluginConfigView>> {
    let manifest = plugin_host.get_plugin_manifest(&plugin_id)?;
    let bounds = Bounds::centered(None, size(px(460.0), px(440.0)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_decorations: Some(WindowDecorations::Client),
            window_background: WindowBackgroundAppearance::Opaque,
            kind: WindowKind::Normal,
            is_movable: true,
            is_resizable: true,
            focus: true,
            show: true,
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title(&format!("{} - HachimiMonitor", manifest.name));
            cx.new(move |_| PluginConfigView::new(config, plugin_host, plugin_id, manifest))
        },
    )
    .ok()
}

fn open_popover_window(
    cx: &mut App,
    config: Arc<RwLock<AppConfig>>,
    metrics: Arc<RwLock<SharedMetrics>>,
    plugin_host: Arc<PluginHost>,
    cmd_tx: async_channel::Sender<AppCommand>,
) -> Option<WindowHandle<PopoverView>> {
    let pop_h = desired_popover_height(&plugin_host.ui_snapshot().active_popover_cards);
    let bounds = Bounds::centered(None, size(px(POPOVER_WIDTH), px(pop_h)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            window_background: WindowBackgroundAppearance::Transparent,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            focus: true,
            show: true,
            ..Default::default()
        },
        move |window, cx| {
            window.set_window_title(POPOVER_WINDOW_TITLE);
            let tx_set = cmd_tx.clone();
            let tx_cls = cmd_tx.clone();
            let tx_act = cmd_tx.clone();
            cx.new(move |cx| {
                cx.observe_window_activation(window, |view: &mut PopoverView, window, _cx| {
                    if !window.is_window_active()
                        && view.opened_instant.elapsed() > Duration::from_millis(200)
                    {
                        (view.on_close)();
                    }
                })
                .detach();
                PopoverView::new(
                    config,
                    metrics,
                    plugin_host,
                    Arc::new(move || {
                        let _ = tx_set.try_send(AppCommand::ClosePopover);
                        let _ = tx_set.try_send(AppCommand::OpenSettings);
                    }),
                    Arc::new(move || {
                        let _ = tx_cls.try_send(AppCommand::ClosePopover);
                    }),
                    Arc::new(move |plugin_id, card_id, action_id| {
                        let _ = tx_act.try_send(AppCommand::PluginCardAction {
                            plugin_id,
                            card_id,
                            action_id,
                        });
                    }),
                )
            })
        },
    )
    .ok()
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let _single_instance =
        match SingleInstanceGuard::acquire("Global\\HachimiMonitor_SingleInstance_V1") {
            Some(g) => g,
            None => return,
        };

    let config = Arc::new(RwLock::new(AppConfig::load()));
    let metrics = Arc::new(RwLock::new(SharedMetrics::default()));
    let plugin_host = PluginHost::new(&config.read());
    let popover_open = Arc::new(AtomicBool::new(false));
    let running = Arc::new(AtomicBool::new(true));

    let (cmd_tx, cmd_rx) = async_channel::unbounded::<AppCommand>();

    // Spawn background metrics collector thread
    {
        let tx = cmd_tx.clone();
        spawn_collector_thread(
            config.clone(),
            metrics.clone(),
            plugin_host.clone(),
            popover_open.clone(),
            running.clone(),
            move || {
                let _ = tx.try_send(AppCommand::MetricsUpdated);
            },
        );
    }

    // Spawn native Windows system tray thread
    {
        let tx = cmd_tx.clone();
        spawn_tray_thread(config.clone(), move |ev| {
            let _ = tx.try_send(AppCommand::Tray(ev));
        });
    }

    let app_config = config.clone();
    let app_metrics = metrics.clone();
    let app_plugins = plugin_host.clone();
    let app_popover_open = popover_open.clone();
    let app_running = running.clone();

    Application::new().run(move |cx: &mut App| {
        let init_plugin_metrics = app_plugins.ui_snapshot().active_bar_metrics;
        let (init_w, init_h) = desired_bar_logical_size(&app_config.read(), &init_plugin_metrics);
        let init_bounds = Bounds::centered(None, size(px(init_w), px(init_h)), cx);

        let bar_tx = cmd_tx.clone();
        let bar_cfg = app_config.clone();
        let bar_met = app_metrics.clone();
        let bar_plug = app_plugins.clone();

        let bar_handle = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(init_bounds)),
                    titlebar: None,
                    window_background: WindowBackgroundAppearance::Transparent,
                    kind: WindowKind::PopUp,
                    is_movable: false,
                    is_resizable: false,
                    focus: false,
                    show: true,
                    ..Default::default()
                },
                move |window, cx| {
                    window.set_window_title(BAR_WINDOW_TITLE);
                    cx.new(move |_| {
                        BarView::new(
                            bar_cfg,
                            bar_met,
                            bar_plug,
                            Arc::new(move |act| match act {
                                BarAction::TogglePopover => {
                                    let _ = bar_tx.try_send(AppCommand::TogglePopover);
                                }
                            }),
                        )
                    })
                },
            )
            .expect("failed to open taskbar overlay window");

        // Reactive command dispatcher (event-driven, zero busy-wait)
        let cmd_cfg = app_config.clone();
        let cmd_met = app_metrics.clone();
        let cmd_plug = app_plugins.clone();
        let cmd_pop_flag = app_popover_open.clone();
        let cmd_running = app_running.clone();
        let cmd_tx_inner = cmd_tx.clone();

        let settings_slot: Arc<RwLock<Option<WindowHandle<SettingsView>>>> =
            Arc::new(RwLock::new(None));
        let popover_slot: Arc<RwLock<Option<WindowHandle<PopoverView>>>> =
            Arc::new(RwLock::new(None));
        let plugin_cfg_slots: Arc<RwLock<BTreeMap<String, WindowHandle<PluginConfigView>>>> =
            Arc::new(RwLock::new(BTreeMap::new()));

        let pop_slot_for_anchor = popover_slot.clone();

        cx.spawn(async move |cx| {
            while let Ok(cmd) = cmd_rx.recv().await {
                match cmd {
                    AppCommand::MetricsUpdated => {
                        let _ = bar_handle.update(cx, |_, _, cx| {
                            cx.notify();
                        });
                        if let Some(pop_h) = *popover_slot.read() {
                            let _ = pop_h.update(cx, |_, _, cx| {
                                cx.notify();
                            });
                        }
                        if let Some(set_h) = *settings_slot.read() {
                            let _ = set_h.update(cx, |_, _, cx| {
                                cx.notify();
                            });
                        }
                    }
                    AppCommand::ConfigChanged => {
                        let _ = bar_handle.update(cx, |_, _, cx| {
                            cx.notify();
                        });
                        if let Some(pop_h) = *popover_slot.read() {
                            let _ = pop_h.update(cx, |_, _, cx| {
                                cx.notify();
                            });
                        }
                    }
                    AppCommand::OpenSettings => {
                        let _ = cx.update(|cx| {
                            let existing = *settings_slot.read();
                            let need_new = match existing {
                                Some(h) => h
                                    .update(cx, |_, window, cx| {
                                        window.activate_window();
                                        cx.notify();
                                    })
                                    .is_err(),
                                None => true,
                            };
                            if need_new {
                                *settings_slot.write() = open_settings_window(
                                    cx,
                                    cmd_cfg.clone(),
                                    cmd_met.clone(),
                                    cmd_plug.clone(),
                                    cmd_tx_inner.clone(),
                                );
                            }
                        });
                    }
                    AppCommand::OpenPluginConfig(plugin_id) => {
                        let _ = cx.update(|cx| {
                            let existing = plugin_cfg_slots.read().get(&plugin_id).copied();
                            let need_new = match existing {
                                Some(h) => h
                                    .update(cx, |_, window, cx| {
                                        window.activate_window();
                                        cx.notify();
                                    })
                                    .is_err(),
                                None => true,
                            };
                            if need_new
                                && let Some(h) = open_plugin_config_window(
                                    cx,
                                    cmd_cfg.clone(),
                                    cmd_plug.clone(),
                                    plugin_id.clone(),
                                )
                            {
                                plugin_cfg_slots.write().insert(plugin_id, h);
                            }
                        });
                    }
                    AppCommand::PluginCardAction {
                        plugin_id,
                        card_id,
                        action_id,
                    } => {
                        let plug = cmd_plug.clone();
                        let cfg_snap = cmd_cfg.read().clone();
                        let met_snap = cmd_met.read().snapshot.clone();
                        let tx_done = cmd_tx_inner.clone();
                        std::thread::Builder::new()
                            .name("plugin-action".into())
                            .spawn(move || {
                                if plug.dispatch_card_action(
                                    &plugin_id, &card_id, &action_id, &cfg_snap, &met_snap,
                                ) {
                                    let _ = tx_done.try_send(AppCommand::MetricsUpdated);
                                }
                            })
                            .ok();
                    }
                    AppCommand::TogglePopover => {
                        let _ = cx.update(|cx| {
                            let existing = popover_slot.write().take();
                            if let Some(h) = existing {
                                let _ = h.update(cx, |_, window, _| {
                                    window.remove_window();
                                });
                                cmd_pop_flag.store(false, Ordering::Relaxed);
                            } else {
                                if let Some(h) = open_popover_window(
                                    cx,
                                    cmd_cfg.clone(),
                                    cmd_met.clone(),
                                    cmd_plug.clone(),
                                    cmd_tx_inner.clone(),
                                ) {
                                    *popover_slot.write() = Some(h);
                                    cmd_pop_flag.store(true, Ordering::Relaxed);
                                    if let (Some(bar_hwnd), Some(pop_hwnd)) = (
                                        find_window_by_title(BAR_WINDOW_TITLE),
                                        find_window_by_title(POPOVER_WINDOW_TITLE),
                                    ) {
                                        configure_popover_window_style(pop_hwnd);
                                        let sf = h
                                            .update(cx, |_, window, _| window.scale_factor())
                                            .unwrap_or(1.0);
                                        let pop_h = desired_popover_height(
                                            &cmd_plug.ui_snapshot().active_popover_cards,
                                        );
                                        let is_top = position_popover_near_bar(
                                            bar_hwnd,
                                            pop_hwnd,
                                            (POPOVER_WIDTH * sf).round() as i32,
                                            (pop_h * sf).round() as i32,
                                        );
                                        let _ = h.update(cx, |view, _, cx| {
                                            view.is_top_taskbar = is_top;
                                            cx.notify();
                                        });
                                    }
                                }
                            }
                        });
                    }
                    AppCommand::ClosePopover => {
                        let _ = cx.update(|cx| {
                            if let Some(h) = popover_slot.write().take() {
                                let _ = h.update(cx, |_, window, _| {
                                    window.remove_window();
                                });
                            }
                            cmd_pop_flag.store(false, Ordering::Relaxed);
                        });
                    }
                    AppCommand::Tray(ev) => match ev {
                        TrayEvent::OpenSettings => {
                            let _ = cmd_tx_inner.try_send(AppCommand::OpenSettings);
                        }
                        TrayEvent::ToggleVisible => {
                            {
                                let mut c = cmd_cfg.write();
                                c.visible = !c.visible;
                                let _ = c.save();
                            }
                            let _ = cmd_tx_inner.try_send(AppCommand::ConfigChanged);
                        }
                        TrayEvent::SetLayout(mode) => {
                            {
                                let mut c = cmd_cfg.write();
                                c.layout_mode = mode;
                                let _ = c.save();
                            }
                            let _ = cmd_tx_inner.try_send(AppCommand::ConfigChanged);
                        }
                        TrayEvent::ToggleMetric(kind) => {
                            {
                                let mut c = cmd_cfg.write();
                                c.toggle_metric(kind);
                                let _ = c.save();
                            }
                            let _ = cmd_tx_inner.try_send(AppCommand::ConfigChanged);
                        }
                        TrayEvent::Quit => {
                            cmd_running.store(false, Ordering::Relaxed);
                            let _ = cx.update(|cx| cx.quit());
                            break;
                        }
                    },
                }
            }
        })
        .detach();

        // Lightweight Windows 11 taskbar anchor & topmost keeper
        let anchor_cfg = app_config.clone();
        let anchor_plug = app_plugins.clone();
        let anchor_running = app_running.clone();
        cx.spawn(async move |cx| {
            let mut styled = false;
            let mut last_click_through = false;
            let mut last_owner_tray: Option<isize> = None;
            let mut last_rect: Option<PhysicalRect> = None;
            let mut last_visible: Option<bool> = None;

            while anchor_running.load(Ordering::Relaxed) {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;

                let Some(bar_hwnd) = find_window_by_title(BAR_WINDOW_TITLE) else {
                    continue;
                };

                let cfg = anchor_cfg.read().clone();
                if !styled || last_click_through != cfg.click_through {
                    configure_overlay_window_style(bar_hwnd, cfg.click_through);
                    styled = true;
                    last_click_through = cfg.click_through;
                }

                // Bind Win32 owner to Shell_TrayWnd (and automatically re-bind if explorer restarts)
                let cur_tray = get_taskbar_hwnd_raw();
                if cur_tray.is_some() && cur_tray != last_owner_tray {
                    last_owner_tray = attach_owner_to_taskbar(bar_hwnd);
                }

                let scale_factor = bar_handle
                    .update(cx, |_, window, _| window.scale_factor())
                    .unwrap_or(1.0);

                let plug_snap = anchor_plug.ui_snapshot();
                let (log_w, log_h) = desired_bar_logical_size(&cfg, &plug_snap.active_bar_metrics);
                let phys_w = (log_w * scale_factor).round() as i32;
                let phys_h = (log_h * scale_factor).round() as i32;
                let offset_px = (cfg.taskbar_offset_x as f32 * scale_factor).round() as i32;

                if let Some((rect, autohide_collapsed)) =
                    compute_bar_rect(cfg.anchor_mode, phys_w, phys_h, offset_px)
                {
                    let fullscreen_hidden = cfg.hide_on_fullscreen && is_fullscreen_app_active();
                    let should_show = cfg.visible && !autohide_collapsed && !fullscreen_hidden;

                    if last_rect != Some(rect) || last_visible != Some(should_show) {
                        position_overlay_window(bar_hwnd, rect, should_show);
                        last_rect = Some(rect);
                        last_visible = Some(should_show);
                    }

                    // Keep popover aligned if open
                    if let Some(pop_h) = *pop_slot_for_anchor.read()
                        && let Some(pop_hwnd) = find_window_by_title(POPOVER_WINDOW_TITLE)
                    {
                        let pop_sf = pop_h
                            .update(cx, |_, window, _| window.scale_factor())
                            .unwrap_or(scale_factor);
                        let pop_h_logical = desired_popover_height(&plug_snap.active_popover_cards);
                        let is_top = position_popover_near_bar(
                            bar_hwnd,
                            pop_hwnd,
                            (POPOVER_WIDTH * pop_sf).round() as i32,
                            (pop_h_logical * pop_sf).round() as i32,
                        );
                        let _ = pop_h.update(cx, |view, _, _| {
                            view.is_top_taskbar = is_top;
                        });
                    }
                }
            }
        })
        .detach();
    });

    running.store(false, Ordering::Relaxed);
}
