use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub struct LocaleInfo {
    pub code: &'static str,
    pub name: &'static str,
    raw: &'static str,
}

/// Register new community translations here — one line per locale file in `locales/`.
pub const ALL_LOCALES: &[LocaleInfo] = &[
    LocaleInfo {
        code: "zh-CN",
        name: "简体中文",
        raw: include_str!("../../locales/zh-CN.toml"),
    },
    LocaleInfo {
        code: "en-US",
        name: "English",
        raw: include_str!("../../locales/en-US.toml"),
    },
    LocaleInfo {
        code: "zh-MS",
        name: "微软中文 (zh-MS)",
        raw: include_str!("../../locales/zh-MS.toml"),
    },
];

#[derive(Deserialize)]
struct LocaleFile {
    #[allow(dead_code)]
    meta: HashMap<String, String>,
    strings: HashMap<String, String>,
}

struct I18nStore {
    tables: HashMap<&'static str, HashMap<String, String>>,
}

static STORE: OnceLock<I18nStore> = OnceLock::new();

fn store() -> &'static I18nStore {
    STORE.get_or_init(|| {
        let mut tables = HashMap::new();
        for loc in ALL_LOCALES {
            let parsed: LocaleFile = toml::from_str(loc.raw)
                .unwrap_or_else(|e| panic!("Invalid locale file {}: {e}", loc.code));
            tables.insert(loc.code, parsed.strings);
        }
        I18nStore { tables }
    })
}

/// Look up a localized string by key, automatically falling back to `en-US` and then the key itself.
pub fn tr(lang: &str, key: &str) -> String {
    let s = store();
    if let Some(table) = s.tables.get(lang) {
        if let Some(val) = table.get(key) {
            return val.clone();
        }
    }
    if let Some(fallback) = s.tables.get("en-US") {
        if let Some(val) = fallback.get(key) {
            return val.clone();
        }
    }
    key.to_string()
}

/// Look up a localized string and replace `{placeholder}` pairs.
pub fn tr_fmt(lang: &str, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = tr(lang, key);
    for (k, v) in args {
        text = text.replace(&format!("{{{k}}}"), v);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_locales_parse_and_have_core_keys() {
        for loc in ALL_LOCALES {
            assert_ne!(tr(loc.code, "app_settings"), "app_settings");
            assert_ne!(tr(loc.code, "reset_btn"), "reset_btn");
            assert_ne!(tr(loc.code, "tray_quit"), "tray_quit");
        }
        assert_eq!(tr("zh-MS", "reset_btn"), "滚回到以前的版本");
        assert_eq!(tr_fmt("en-US", "enabled_count", &[("n", "6")]), "6 active");
    }
}
