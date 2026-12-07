use std::collections::BTreeSet;
use windows::Win32::Foundation::LPARAM;
use windows::Win32::Graphics::Gdi::{
    DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW,
};

const RECOMMENDED_FONTS: &[&str] = &[
    "Consolas",
    "Cascadia Mono",
    "Cascadia Code",
    "JetBrains Mono",
    "Maple Mono",
    "Fira Code",
    "Sarasa Mono SC",
    "Segoe UI",
    "Microsoft YaHei UI",
    "Bahnschrift",
    "Arial",
];

unsafe extern "system" fn enum_font_proc(
    lpelfe: *const LOGFONTW,
    _lpntme: *const TEXTMETRICW,
    _font_type: u32,
    lparam: LPARAM,
) -> i32 {
    if lpelfe.is_null() || lparam.0 == 0 {
        return 1;
    }
    let set = unsafe { &mut *(lparam.0 as *mut BTreeSet<String>) };
    let face = unsafe { &(*lpelfe).lfFaceName };
    let len = face.iter().position(|&c| c == 0).unwrap_or(face.len());
    let name = String::from_utf16_lossy(&face[..len]).trim().to_string();
    // Skip vertical CJK "@..." variants and empty names
    if !name.is_empty() && !name.starts_with('@') {
        set.insert(name);
    }
    1
}

/// Enumerates installed Windows font families, putting recommended clean UI/monospace fonts first.
pub fn list_installed_fonts() -> Vec<String> {
    let mut set = BTreeSet::new();
    unsafe {
        let hdc = GetDC(None);
        if !hdc.0.is_null() {
            let mut lf = LOGFONTW {
                lfCharSet: DEFAULT_CHARSET,
                ..Default::default()
            };
            let _ = EnumFontFamiliesExW(
                hdc,
                &mut lf,
                Some(enum_font_proc),
                LPARAM(&mut set as *mut BTreeSet<String> as isize),
                0,
            );
            let _ = ReleaseDC(None, hdc);
        }
    }

    let mut result = Vec::with_capacity(set.len().max(4));
    for &rec in RECOMMENDED_FONTS {
        if set.remove(rec) {
            result.push(rec.to_string());
        }
    }
    result.extend(set);
    if result.is_empty() {
        result.push("Consolas".to_string());
    }
    result
}
