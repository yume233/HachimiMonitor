# Contributing Translations to HachimiMonitor

HachimiMonitor uses flat TOML locale files embedded at compile time with automatic fallback to `en-US` for any missing keys.

## How to Add a New Language

1. Copy `locales/en-US.toml` to `locales/<bcp47-code>.toml` (for example `locales/ja-JP.toml` or `locales/zh-TW.toml`).
2. Update `[meta]` with your locale `code` and native display `name`, then translate the entries under `[strings]`. Keep `{placeholders}` like `{n}`, `{font}`, `{src}`, `{temp}`, `{link}` intact.
3. Register the new locale in `src/i18n/mod.rs` inside `ALL_LOCALES` (one line):
   ```rust
   LocaleDef { code: "ja-JP", name: "日本語", raw: include_str!("../../locales/ja-JP.toml") },
   ```
4. Run `cargo test --workspace` to verify all locale files parse cleanly.
