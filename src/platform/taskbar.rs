use crate::config::AnchorMode;
use std::mem::size_of;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_EXTENDED_FRAME_BOUNDS,
    DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::{
    ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHAppBarMessage, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GWL_EXSTYLE, GWL_STYLE, GWLP_HWNDPARENT, GetClassNameW,
    GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HWND_TOPMOST,
    IsWindowVisible, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetForegroundWindow, SetWindowLongPtrW, SetWindowLongW, SetWindowPos,
    WS_BORDER, WS_CAPTION,
    WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
};
use windows::core::PCWSTR;

pub const BAR_WINDOW_TITLE: &str = "HachimiMonitor_Taskbar_Overlay";
pub const POPOVER_WINDOW_TITLE: &str = "HachimiMonitor_Detail_Popover";

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn find_window_by_title(title: &str) -> Option<HWND> {
    unsafe {
        let wide = to_wide(title);
        let hwnd = FindWindowW(None, PCWSTR(wide.as_ptr())).ok()?;
        if hwnd.0.is_null() {
            None
        } else {
            Some(hwnd)
        }
    }
}

pub fn configure_overlay_window_style(hwnd: HWND, click_through: bool) {
    unsafe {
        // Strip all Win32 border/frame styles so the overlay is pure borderless content
        let mut style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        style &= !(WS_BORDER.0 | WS_DLGFRAME.0 | WS_THICKFRAME.0 | WS_CAPTION.0);
        style |= WS_POPUP.0;
        SetWindowLongW(hwnd, GWL_STYLE, style as i32);

        let mut ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        ex_style |= WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0;
        ex_style &= !WS_EX_APPWINDOW.0;
        if click_through {
            ex_style |= WS_EX_TRANSPARENT.0;
        } else {
            ex_style &= !WS_EX_TRANSPARENT.0;
        }
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style as i32);

        // Disable Windows 11 DWM non-client rendering, 1px popup border & rounding
        let ncrp = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &ncrp as *const _ as *const _,
            size_of_val(&ncrp) as u32,
        );
        let no_border: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const u32 as *const _,
            size_of::<u32>() as u32,
        );
        let no_round = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &no_round as *const _ as *const _,
            size_of_val(&no_round) as u32,
        );

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Configures the floating detail popover: borderless, topmost, hidden from Alt+Tab,
/// and ACTIVATABLE so clicking anywhere outside fires focus-loss and auto-dismisses it.
pub fn configure_popover_window_style(hwnd: HWND) {
    unsafe {
        let mut style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        style &= !(WS_BORDER.0 | WS_DLGFRAME.0 | WS_THICKFRAME.0 | WS_CAPTION.0);
        style |= WS_POPUP.0;
        SetWindowLongW(hwnd, GWL_STYLE, style as i32);

        let mut ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        ex_style |= WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0;
        ex_style &= !(WS_EX_APPWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0);
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style as i32);

        let ncrp = DWMNCRP_DISABLED;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &ncrp as *const _ as *const _,
            size_of_val(&ncrp) as u32,
        );
        let no_border: u32 = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &no_border as *const u32 as *const _,
            size_of::<u32>() as u32,
        );
        let no_round = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &no_round as *const _ as *const _,
            size_of_val(&no_round) as u32,
        );

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Returns `true` if Windows taskbar is currently using Light theme.
pub fn is_system_taskbar_light() -> bool {
    unsafe {
        let subkey =
            to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let val_name = to_wide("SystemUsesLightTheme");
        let mut hkey = Default::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let mut val: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        ok && val == 1
    }
}

/// Sets `Shell_TrayWnd` as the Win32 Owner (GWLP_HWNDPARENT) of our top-level popup overlay.
/// Unlike `SetParent`, this does NOT embed into Win11 XAML Islands, yet natively guarantees:
/// 1. Our overlay stays locked above `Shell_TrayWnd` even when clicking/right-clicking the taskbar.
/// 2. Our overlay is immune to "Show Desktop" (Win+D).
pub fn attach_owner_to_taskbar(hwnd: HWND) -> Option<isize> {
    unsafe {
        let tray_cls = to_wide("Shell_TrayWnd");
        let tray_hwnd = FindWindowW(PCWSTR(tray_cls.as_ptr()), None).ok()?;
        if tray_hwnd.0.is_null() {
            return None;
        }
        SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, tray_hwnd.0 as isize);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        Some(tray_hwnd.0 as isize)
    }
}

pub fn get_taskbar_hwnd_raw() -> Option<isize> {
    unsafe {
        let tray_cls = to_wide("Shell_TrayWnd");
        let tray_hwnd = FindWindowW(PCWSTR(tray_cls.as_ptr()), None).ok()?;
        if tray_hwnd.0.is_null() {
            None
        } else {
            Some(tray_hwnd.0 as isize)
        }
    }
}

pub fn is_fullscreen_app_active() -> bool {
    unsafe {
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                return true;
            }
        }

        let fg = GetForegroundWindow();
        if fg.0.is_null() || !IsWindowVisible(fg).as_bool() {
            return false;
        }

        // Ignore our own process windows
        let mut fg_pid: u32 = 0;
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if fg_pid == GetCurrentProcessId() {
            return false;
        }

        // Ignore taskbar, desktop shell, context menus, and Win11 shell flyouts
        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(fg, &mut cls_buf) as usize;
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len]);
            if matches!(
                cls.as_str(),
                "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Progman"
                    | "WorkerW"
                    | "#32768"
                    | "NotifyIconOverflowWindow"
                    | "TopLevelWindowForOverflowXamlIsland"
                    | "Windows.UI.Core.CoreWindow"
                    | "XamlExplorerHostIslandWindow"
            ) {
                return false;
            }
        }

        // Normal maximized windows with a titlebar are NOT fullscreen games/videos
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        if (style & WS_CAPTION.0) == WS_CAPTION.0 {
            return false;
        }

        let mut fg_rect = RECT::default();
        let got_rect = DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut fg_rect as *mut RECT as *mut _,
            size_of::<RECT>() as u32,
        )
        .is_ok()
            || GetWindowRect(fg, &mut fg_rect).is_ok();
        if !got_rect {
            return false;
        }

        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
            return false;
        }

        let mr = mi.rcMonitor;
        fg_rect.left <= mr.left
            && fg_rect.top <= mr.top
            && fg_rect.right >= mr.right
            && fg_rect.bottom >= mr.bottom
    }
}

pub fn is_taskbar_autohide_collapsed(tray_rect: &RECT) -> bool {
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            ..Default::default()
        };
        let state = SHAppBarMessage(ABM_GETSTATE, &mut abd);
        if (state & ABS_AUTOHIDE as usize) == 0 {
            return false;
        }
        let h = tray_rect.bottom - tray_rect.top;
        if h <= 4 {
            return true;
        }
        let tray_cls = to_wide("Shell_TrayWnd");
        if let Ok(tray) = FindWindowW(PCWSTR(tray_cls.as_ptr()), None) {
            let monitor = MonitorFromWindow(tray, MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                if tray_rect.top >= mi.rcMonitor.bottom - 4 {
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Computes the desired physical pixel rectangle for the taskbar bar overlay.
pub fn compute_bar_rect(
    anchor: AnchorMode,
    desired_w_px: i32,
    desired_h_px: i32,
    offset_x_px: i32,
) -> Option<(PhysicalRect, bool)> {
    unsafe {
        let tray_cls = to_wide("Shell_TrayWnd");
        let tray_hwnd = FindWindowW(PCWSTR(tray_cls.as_ptr()), None).ok()?;
        let mut tray_rect = RECT::default();
        GetWindowRect(tray_hwnd, &mut tray_rect).ok()?;

        let collapsed = is_taskbar_autohide_collapsed(&tray_rect);
        let notify_cls = to_wide("TrayNotifyWnd");
        let notify_rect = FindWindowExW(Some(tray_hwnd), None, PCWSTR(notify_cls.as_ptr()), None)
            .ok()
            .and_then(|nh| {
                let mut nr = RECT::default();
                if GetWindowRect(nh, &mut nr).is_ok() && (nr.bottom - nr.top) >= 20 {
                    Some(nr)
                } else {
                    None
                }
            });

        // Match full taskbar height so GPUI's vertical centering aligns cleanly with the Win11 taskbar
        let bar_top = tray_rect.top;
        let bar_h = (tray_rect.bottom - tray_rect.top).max(32);

        let rect = match anchor {
            AnchorMode::TaskbarTrayLeft => {
                let anchor_right = notify_rect
                    .filter(|nr| nr.left > tray_rect.left)
                    .map(|nr| nr.left)
                    .unwrap_or(tray_rect.right - 220);
                let x = (anchor_right - desired_w_px - offset_x_px).max(tray_rect.left + 8);
                PhysicalRect {
                    x,
                    y: bar_top,
                    width: desired_w_px,
                    height: bar_h,
                }
            }
            AnchorMode::TaskbarLeft => PhysicalRect {
                x: tray_rect.left + offset_x_px.max(4),
                y: bar_top,
                width: desired_w_px,
                height: bar_h,
            },
            AnchorMode::Floating { x, y } => PhysicalRect {
                x,
                y,
                width: desired_w_px,
                height: desired_h_px,
            },
        };

        Some((rect, collapsed))
    }
}

pub fn position_overlay_window(hwnd: HWND, rect: PhysicalRect, visible: bool) {
    unsafe {
        let flags = if visible {
            SWP_NOACTIVATE | SWP_SHOWWINDOW
        } else {
            SWP_NOACTIVATE | SWP_HIDEWINDOW
        };
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            flags,
        );
    }
}

/// Positions the popover neatly below a top-docked taskbar or above a bottom-docked taskbar.
/// Returns `true` if the taskbar is docked near the top of the monitor.
pub fn position_popover_near_bar(
    bar_hwnd: HWND,
    pop_hwnd: HWND,
    pop_w_px: i32,
    pop_h_px: i32,
) -> bool {
    unsafe {
        let mut bar_rect = RECT::default();
        if GetWindowRect(bar_hwnd, &mut bar_rect).is_err() {
            return false;
        }
        let monitor = MonitorFromWindow(bar_hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mon_left, mon_right, mon_top, mon_bottom) =
            if GetMonitorInfoW(monitor, &mut mi).as_bool() {
                (
                    mi.rcMonitor.left,
                    mi.rcMonitor.right,
                    mi.rcMonitor.top,
                    mi.rcMonitor.bottom,
                )
            } else {
                (0, 1920, 0, 1080)
            };

        let bar_center_x = (bar_rect.left + bar_rect.right) / 2;
        let x = (bar_center_x - pop_w_px / 2)
            .clamp(mon_left + 8, (mon_right - pop_w_px - 8).max(mon_left + 8));

        let is_top_taskbar = bar_rect.top < (mon_top + mon_bottom) / 2;
        let y = if is_top_taskbar {
            (bar_rect.bottom + 8).min((mon_bottom - pop_h_px - 8).max(mon_top + 8))
        } else {
            (bar_rect.top - pop_h_px - 8).max(mon_top + 8)
        };

        let _ = SetWindowPos(
            pop_hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            pop_w_px,
            pop_h_px,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        is_top_taskbar
    }
}
