# HachimiMonitor 开发文档

本文档面向想要二次开发、调试或贡献代码的开发者，说明项目目录结构、核心设计决策与构建要点。

---

## 目录结构

```text
.
├── assets/
│   ├── logo.png / logo.ico      # 应用头像图标（嵌入 exe 与 GPUI 界面）
│   ├── tray_32.bgra             # 预烘焙 32×32 BGRA 托盘图标像素
│   ├── app.manifest             # Windows UAC (requireAdministrator) + Common-Controls v6 + PerMonitorV2
│   ├── app.rc / app_icon_only.rc
│   └── pawnio/
│       ├── PawnIO_setup.exe     # 官方签名 PawnIO 驱动安装包（内嵌）
│       ├── RyzenSMU.bin         # AMD Zen 1–5 SMU 读取模块
│       ├── AMDFamily17.bin      # AMD Family 17h/19h/1Ah RAPL 功耗 MSR 模块
│       └── IntelMSR.bin         # Intel Core 温度与 RAPL MSR 读取模块
├── crates/
│   └── hachimi-plugin-sdk/      # 宿主与插件共享的 NDJSON 协议定义与 stdio 运行时 SDK
├── docs/
│   ├── DEVELOPMENT.md           # 架构与开发文档
│   └── PLUGINS.md               # 插件安全模型、SDK 与协议规范
├── examples/
│   └── plugins/cpu-power/       # 基于 hachimi-plugin-sdk 的 CPU 功耗参考插件
├── locales/                     # 外部 TOML 多语言文件（编译期嵌入）
│   ├── en-US.toml
│   ├── zh-CN.toml
│   ├── zh-MS.toml
│   └── README.md
├── src/
│   ├── main.rs                  # 入口、窗口生命周期、async-channel 事件分发、任务栏锚定循环
│   ├── config/mod.rs            # TOML 原子持久化、统一指标排序（内置+插件）、视觉模式、计划任务自启
│   ├── i18n/mod.rs              # 多语言加载器与 en-US 自动回退
│   ├── metrics/
│   │   ├── mod.rs               # 独立后台采集线程、SharedMetrics 与插件周期调度
│   │   ├── model.rs             # 快照、60s 环形历史、热力比值计算与格式化
│   │   ├── cpu_mem.rs           # GetSystemTimes / GlobalMemoryStatusEx / PDH 频率 / 按需 Top5 进程
│   │   ├── gpu.rs               # 动态加载 nvml.dll + Windows PDH 通用回退
│   │   ├── network.rs           # GetIfTable2 差分、虚拟网卡过滤、协商带宽读取
│   │   ├── disk.rs              # PDH PhysicalDisk 读写速率
│   │   └── pawnio.rs            # 动态加载 PawnIOLib.dll、SMU/MSR 温度与 RAPL 功耗解码、驱动释放
│   ├── platform/
│   │   ├── taskbar.rs           # 任务栏追踪、GWLP_HWNDPARENT 绑定、DWM 去边框、全屏检测
│   │   ├── tray.rs              # 原生 Win32 隐藏消息窗口托盘图标、右键菜单、桌面通知与剪贴板
│   │   ├── fonts.rs             # GDI EnumFontFamiliesExW 枚举本机字体
│   │   └── single_instance.rs   # Windows Named Mutex 单实例保护（支持提权重启平滑交接）
│   ├── plugins/
│   │   ├── mod.rs               # PluginHost 发现、权限审批、熔断、限流通知与 E2E 沙箱集成测试
│   │   ├── manifest.rs          # plugin.toml 解析、ID/路径穿越校验与权限风险分级
│   │   ├── protocol.rs          # 重导出 hachimi-plugin-sdk 并提供 HostMetricsView 转换
│   │   └── sandbox.rs           # 降权受限令牌、Windows Job Object 资源隔离与超时管道读写
│   └── ui/
│       ├── theme.rs             # 中性色板、热力插值、绿→黄→红进度填充色与自定义文字色解析
│       ├── logo.rs              # 嵌入式 PNG 解码缓存
│       ├── bar_view.rs          # 任务栏悬浮条（VSync 动画、背景进度条、文字投影/描边）
│       ├── popover_view.rs      # 点击悬浮详情窗（内置+插件 Bento 卡片、32 柱动画与交互按钮）
│       ├── plugin_config_view.rs# 插件独立声明式配置窗口
│       └── settings/            # 模块化设置面板（mod / metrics / appearance / hardware / plugins / system）
├── .github/
│   ├── ISSUE_TEMPLATE/          # Bug / Feature 议题模板
│   ├── PULL_REQUEST_TEMPLATE.md
│   └── workflows/
│       ├── ci.yml               # Push / PR 自动运行 fmt、clippy -D warnings、workspace test 与 release check
│       └── release.yml          # Tag v* 或手动 workflow_dispatch 自动构建并发布 GitHub Release
├── CONTRIBUTING.md              # 贡献指南
└── build.rs                     # Release 嵌入完整清单与图标；Debug/Test 仅嵌入图标以允许非提权跑测试
```

---

## 核心技术设计

### 1. Windows 11 任务栏悬浮与 Z-Order 稳定

Windows 11 任务栏由 XAML Islands + DirectComposition 驱动，使用传统 `SetParent` 强行嵌入子窗口容易引发 DPI 错位、闪烁或 `explorer.exe` 崩溃。

本项目的做法：
1. 创建无边框透明 GPUI `WindowKind::PopUp` 窗口，在 Win32 层移除 `WS_BORDER / WS_DLGFRAME / WS_THICKFRAME / WS_CAPTION`，并通过 `DwmSetWindowAttribute` 禁用 `DWMWA_NCRENDERING_POLICY`、`DWMWA_BORDER_COLOR` 与圆角。
2. 使用 **`SetWindowLongPtrW(bar_hwnd, GWLP_HWNDPARENT, Shell_TrayWnd)`** 将任务栏设为顶层窗口的 **Owner**（而非 `SetParent` 子窗口）。Windows 窗口管理器会自动保证 Owned 窗口始终位于任务栏正上方，且不受点击任务栏、右键菜单与 `Win+D` 显示桌面影响。
3. 后台低频（350ms）校验 `Shell_TrayWnd` 句柄与位置变化，支持任务栏自动隐藏、顶部/底部切换、`explorer.exe` 重启自愈与全屏游戏避让（通过 `QUNS_RUNNING_D3D_FULL_SCREEN` + `DWMWA_EXTENDED_FRAME_BOUNDS` 过滤普通最大化窗口）。

### 2. 低功耗按需渲染 + VSync 丝滑动画

- 数据采集运行在独立 OS 线程 `hachimi-collector`，未勾选的指标直接跳过；Top 5 进程仅在详情浮窗打开期间（`popover_open == true`）按需枚举。
- UI 线程不轮询，仅在收到 `async-channel` 的 `MetricsUpdated` 时触发 `cx.notify()`。
- 收到新样本后，`BarView` 与 `PopoverView` 通过 `window.request_animation_frame()` 在 **240ms** 内按显示器原生刷新率进行 `ease-out-quart` 插值（数值、热力颜色、进度条与 32 根柱状图同步过渡），动画结束立即停止请求帧，静止时 GPU 占用趋近于 0。

### 3. PawnIO 原生 CPU 温度与 RAPL 功耗读取

`src/metrics/pawnio.rs` 在运行时动态加载 `PawnIOLib.dll`，根据 `__cpuid(0)` 判断 CPU 厂商：
- **AMD (`AuthenticAMD`)**：加载内嵌 `RyzenSMU.bin`，调用 `ioctl_read_smu_register(0x00059800)` 解出 Tctl/Tdie 温度；同时加载 `AMDFamily17.bin` 读取 RAPL 能量寄存器（`0xC001_0299` / `0xC001_029B`）计算只读 CPU 封装功耗（供插件通过 `HostMetricsView` 订阅）。
- **Intel (`GenuineIntel`)**：加载内嵌 `IntelMSR.bin`，读取 `MSR 0x1A2`（TjMax）、`0x1B1 / 0x19C` 计算封装温度，并通过 `0x0606 / 0x0611` 读取 RAPL 封装功耗。

### 4. 进程外插件系统与共享 SDK

- 仓库为 Cargo Workspace，协议结构体与 stdio 循环集中维护在 `crates/hachimi-plugin-sdk`，主程序与第三方插件共享同一份类型定义。
- 插件始终以**降权受限令牌 + Windows Job Object** 在进程外运行，详细安全边界与协议见 [PLUGINS.md](PLUGINS.md)。
- 任务栏监控项通过 `AppConfig.metric_order` 统一管理内置项（`builtin:<Kind>`）与插件项（`plugin:<id>:<metric_id>`）的混排顺序。

### 5. 清单与测试构建分离

`gpui` 的默认特性 `windows-manifest` 会注入一份默认清单。为了同时满足：
- Release 产物内置 `requireAdministrator` + `Microsoft.Windows.Common-Controls 6.0.0.0`（`TaskDialogIndirect` 必需）+ `PerMonitorV2`；
- 本地与 CI 能在非管理员终端直接跑 `cargo test`；

我们在 `Cargo.toml` 中关闭了 `gpui` 的 `windows-manifest` 特性，并由 `build.rs` 根据 `PROFILE` 自动选择：
- `release`：编译 `assets/app.rc`（含图标与完整 UAC 清单）
- `debug` / `test`：编译 `assets/app_icon_only.rc`（仅图标，不强制提权）

---

## 扩展指南

### 新增监控指标

1. 在 `src/config/mod.rs` 的 `MetricKind` 枚举中添加变体，并补齐 `i18n_key()`、`short_label()` 与 `all()`。
2. 在 `src/metrics/model.rs` 的 `MetricsSnapshot` 中新增字段，并更新 `lerp()`、`raw_value()`、`heat_ratio()` 与 `format_compact()`。
3. 在 `src/metrics/mod.rs` 的后台采集循环中填充该字段（按 `cfg.is_enabled(...)` 按需采集）。
4. 在 `locales/*.toml` 中添加对应的 `metric_*` 翻译键。

### 新增界面语言

参见 [locales/README.md](../locales/README.md)：复制 `locales/en-US.toml`、翻译键值，在 `src/i18n/mod.rs` 的 `ALL_LOCALES` 中注册一行即可。

---

## 构建注意事项

- **Release 找不到 `fxc.exe`**：`gpui` 在 Release 模式下会在构建期调用 Windows SDK 的 `fxc.exe` 预编译着色器。将 `Windows Kits\10\bin\<version>\x64` 加入 `PATH` 即可（CI 工作流已自动查找并注入）。
- **链接提示 `LNK1158: 无法运行 cvtres.exe`**：将 MSVC 工具链目录（例如 `...\VC\Tools\MSVC\<ver>\bin\HostX64\x64`）加入当前终端 `PATH` 后重新构建即可。
- **本地完整门禁检查**：
  ```powershell
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo check --workspace --release
  ```
- **配置文件与插件目录**：
  - 主配置：`%APPDATA%\HachimiMonitor\HachimiMonitor\config\config.toml`
  - 插件目录：`%APPDATA%\HachimiMonitor\HachimiMonitor\config\plugins\`
