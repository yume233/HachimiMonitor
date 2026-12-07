# Contributing to HachimiMonitor

Thank you for your interest in contributing to **HachimiMonitor**!

## Development Environment

- **OS**: Windows 11 (x86_64)
- **Toolchain**: Rust stable (`edition = "2024"`) with `rustfmt` and `clippy`
- **Windows SDK**: Windows 10/11 SDK with `fxc.exe` on `PATH` (required by GPUI DirectX shaders)

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) for detailed architecture notes and local build instructions.

## Workspace Layout

```text
.
├── src/                        # Main HachimiMonitor binary (GPUI UI, Win32 platform, metrics, plugin host)
├── crates/hachimi-plugin-sdk/  # Shared NDJSON plugin protocol types & stdio runtime SDK
├── examples/plugins/cpu-power/ # Reference out-of-process plugin using hachimi-plugin-sdk
├── locales/                    # TOML translation files (zero-code i18n)
└── docs/                       # Plugin development guide & documentation
```

## Before Opening a Pull Request

Please make sure all CI checks pass locally:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check --workspace --release
```

## Guidelines

- **Translations**: Adding a new language only requires dropping a `<lang>.toml` file under `locales/` and registering it in `src/i18n/mod.rs`. See [locales/README.md](locales/README.md).
- **Plugins**: Third-party plugins should depend on `hachimi-plugin-sdk` and declare minimal required permissions in `plugin.toml`. See [docs/PLUGINS.md](docs/PLUGINS.md).
- **Commit Messages**: Use clear, conventional prefixes (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `chore:`).
