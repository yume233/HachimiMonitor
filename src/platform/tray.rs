use crate::config::{AppConfig, LayoutMode, MetricKind};
use crate::i18n::tr;
use parking_lot::{Mutex, RwLock};
use std::collections::VecDeque;
use std::mem::size_of;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, HICON, HWND_MESSAGE,
    ICONINFO, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu, TranslateMessage, WM_APP,
    WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};
use windows::core::PCWSTR;

const WM_TRAYICON: u32 = WM_APP + 42;
const WM_TRAY_NOTIFY: u32 = WM_APP + 43;
const TRAY_ICON_ID: u32 = 1001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyLevel {
    Info,
    Warn,
    Error,
}

static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static NOTIFY_QUEUE: OnceLock<Mutex<VecDeque<(String, String, NotifyLevel)>>> = OnceLock::new();

fn notify_queue() -> &'static Mutex<VecDeque<(String, String, NotifyLevel)>> {
    NOTIFY_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Dispatches a native Windows 11 desktop notification via the resident tray icon.
/// Thread-safe and non-blocking; safe to call from any background or UI thread.
pub fn send_tray_notification(title: &str, body: &str, level: NotifyLevel) {
    let raw_hwnd = TRAY_HWND.load(Ordering::Relaxed);
    if raw_hwnd == 0 {
        return;
    }
    {
        let mut q = notify_queue().lock();
        if q.len() >= 16 {
            q.pop_front();
        }
        q.push_back((title.to_string(), body.to_string(), level));
    }
    unsafe {
        let hwnd = HWND(raw_hwnd as *mut std::ffi::c_void);
        let _ = PostMessageW(Some(hwnd), WM_TRAY_NOTIFY, WPARAM(0), LPARAM(0));
    }
}

unsafe fn flush_tray_notifications(hwnd: HWND) {
    let items: Vec<(String, String, NotifyLevel)> = {
        let mut q = notify_queue().lock();
        q.drain(..).collect()
    };
    for (title, body, level) in items {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_INFO,
            dwInfoFlags: match level {
                NotifyLevel::Info => NIIF_INFO,
                NotifyLevel::Warn => NIIF_WARNING,
                NotifyLevel::Error => NIIF_ERROR,
            },
            ..Default::default()
        };
        for (i, ch) in title.encode_utf16().take(63).enumerate() {
            nid.szInfoTitle[i] = ch;
        }
        for (i, ch) in body.encode_utf16().take(255).enumerate() {
            nid.szInfo[i] = ch;
        }
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }
}

const CMD_OPEN_SETTINGS: usize = 100;
const CMD_TOGGLE_VISIBLE: usize = 101;
const CMD_LAYOUT_DUAL: usize = 102;
const CMD_LAYOUT_SINGLE: usize = 103;
const CMD_QUIT: usize = 199;
const CMD_METRIC_BASE: usize = 200;

#[derive(Debug, Clone, Copy)]
pub enum TrayEvent {
    OpenSettings,
    ToggleVisible,
    SetLayout(LayoutMode),
    ToggleMetric(MetricKind),
    Quit,
}

struct TrayGlobal {
    config: Arc<RwLock<AppConfig>>,
    on_event: Box<dyn Fn(TrayEvent) + Send + Sync>,
    taskbar_created_msg: u32,
}

static TRAY_STATE: OnceLock<TrayGlobal> = OnceLock::new();

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const TRAY_BGRA_32: &[u8] = include_bytes!("../../assets/tray_32.bgra");

/// Creates the 32x32 Win32 HICON from the embedded HachimiMonitor avatar BGRA pixels.
unsafe fn create_programmatic_icon() -> HICON {
    const W: i32 = 32;
    const H: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: W,
            biHeight: -H, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
    let Ok(color_bmp) =
        (unsafe { CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) })
    else {
        return HICON::default();
    };

    if !bits.is_null() && TRAY_BGRA_32.len() == (W * H * 4) as usize {
        unsafe {
            std::ptr::copy_nonoverlapping(
                TRAY_BGRA_32.as_ptr(),
                bits as *mut u8,
                TRAY_BGRA_32.len(),
            );
        }
    }

    let mask_bmp = unsafe { CreateBitmap(W, H, 1, 1, None) };
    let icon_info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let icon = unsafe { CreateIconIndirect(&icon_info).unwrap_or_default() };
    unsafe {
        let _ = DeleteObject(color_bmp.into());
        let _ = DeleteObject(mask_bmp.into());
    }
    icon
}

unsafe fn add_tray_icon(hwnd: HWND, icon: HICON) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAYICON,
        hIcon: icon,
        ..Default::default()
    };
    let tip = "HachimiMonitor 哈基米监控";
    for (i, ch) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }
    let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Some(state) = TRAY_STATE.get() else {
        return;
    };
    let Ok(hmenu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };

    let cfg = state.config.read().clone();

    let add_item = |id: usize, text: &str, checked: Option<bool>| unsafe {
        let wide = to_wide(text);
        let flags = match checked {
            Some(true) => MF_STRING | MF_CHECKED,
            Some(false) => MF_STRING | MF_UNCHECKED,
            None => MF_STRING,
        };
        let _ = AppendMenuW(hmenu, flags, id, PCWSTR(wide.as_ptr()));
    };

    let lang = cfg.language.as_str();
    add_item(CMD_OPEN_SETTINGS, &tr(lang, "tray_open_settings"), None);
    add_item(
        CMD_TOGGLE_VISIBLE,
        &tr(lang, "tray_show_bar"),
        Some(cfg.visible),
    );
    unsafe {
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
    }
    add_item(
        CMD_LAYOUT_DUAL,
        &tr(lang, "tray_layout_dual"),
        Some(cfg.layout_mode == LayoutMode::DualRow),
    );
    add_item(
        CMD_LAYOUT_SINGLE,
        &tr(lang, "tray_layout_single"),
        Some(cfg.layout_mode == LayoutMode::SingleRow),
    );
    unsafe {
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
    }

    for (idx, &kind) in MetricKind::all().iter().enumerate() {
        add_item(
            CMD_METRIC_BASE + idx,
            &kind.display_name(lang),
            Some(cfg.is_enabled(kind)),
        );
    }

    unsafe {
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
    }
    add_item(CMD_QUIT, &tr(lang, "tray_quit"), None);

    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);

        let id = cmd.0 as usize;
        if id == CMD_OPEN_SETTINGS {
            (state.on_event)(TrayEvent::OpenSettings);
        } else if id == CMD_TOGGLE_VISIBLE {
            (state.on_event)(TrayEvent::ToggleVisible);
        } else if id == CMD_LAYOUT_DUAL {
            (state.on_event)(TrayEvent::SetLayout(LayoutMode::DualRow));
        } else if id == CMD_LAYOUT_SINGLE {
            (state.on_event)(TrayEvent::SetLayout(LayoutMode::SingleRow));
        } else if id == CMD_QUIT {
            (state.on_event)(TrayEvent::Quit);
        } else if id >= CMD_METRIC_BASE {
            let idx = id - CMD_METRIC_BASE;
            if let Some(&kind) = MetricKind::all().get(idx) {
                (state.on_event)(TrayEvent::ToggleMetric(kind));
            }
        }
    }
}

static TRAY_ICON_HANDLE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(state) = TRAY_STATE.get()
        && state.taskbar_created_msg != 0
        && msg == state.taskbar_created_msg
    {
        let raw = TRAY_ICON_HANDLE.load(std::sync::atomic::Ordering::Relaxed);
        if raw != 0 {
            unsafe { add_tray_icon(hwnd, HICON(raw as *mut std::ffi::c_void)) };
        }
        return LRESULT(0);
    }

    match msg {
        WM_TRAYICON => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_RBUTTONUP {
                unsafe { show_context_menu(hwnd) };
            } else if (event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK)
                && let Some(state) = TRAY_STATE.get()
            {
                (state.on_event)(TrayEvent::OpenSettings);
            }
            LRESULT(0)
        }
        WM_TRAY_NOTIFY => {
            unsafe { flush_tray_notifications(hwnd) };
            LRESULT(0)
        }
        WM_DESTROY => {
            TRAY_HWND.store(0, Ordering::Relaxed);
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub fn spawn_tray_thread(
    config: Arc<RwLock<AppConfig>>,
    on_event: impl Fn(TrayEvent) + Send + Sync + 'static,
) {
    let taskbar_created_msg = unsafe {
        let name = to_wide("TaskbarCreated");
        RegisterWindowMessageW(PCWSTR(name.as_ptr()))
    };

    let _ = TRAY_STATE.set(TrayGlobal {
        config,
        on_event: Box::new(on_event),
        taskbar_created_msg,
    });

    std::thread::Builder::new()
        .name("hachimi-tray".to_string())
        .spawn(move || unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name = to_wide("HachimiMonitorTrayHiddenWnd");

            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                Default::default(),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(class_name.as_ptr()),
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                Some(hinstance.into()),
                None,
            ) else {
                return;
            };

            let icon = create_programmatic_icon();
            TRAY_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
            TRAY_ICON_HANDLE.store(icon.0 as isize, std::sync::atomic::Ordering::Relaxed);
            add_tray_icon(hwnd, icon);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: TRAY_ICON_ID,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            if !icon.0.is_null() {
                let _ = DestroyIcon(icon);
            }
            let _ = DestroyWindow(hwnd);
        })
        .expect("failed to spawn tray thread");
}

/// Safely copies UTF-16 text to the Windows clipboard (capped at 4 KiB).
pub fn write_clipboard_text(text: &str) -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text
        .chars()
        .take(2048)
        .collect::<String>()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        let _ = GlobalUnlock(hmem);
        let ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0))).is_ok();
        let _ = CloseClipboard();
        ok
    }
}
