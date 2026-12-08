<div align="center">

<img src="assets/logo.png" width="84" height="84" alt="HachimiMonitor" />

# HachimiMonitor

**原生 Windows 11 任务栏系统监控工具**

基于 Rust 与 [GPUI](https://www.gpui.rs/) 构建 · 单文件便携 · 按需 VSync 渲染 · 进程外沙箱插件

<p>
  <a href="https://github.com/yume233/HachimiMonitor/releases/latest">
    <img src="https://img.shields.io/github/v/release/yume233/HachimiMonitor?style=flat-square&color=18181b&labelColor=09090b&label=Release" alt="Release" />
  </a>
  <a href="https://github.com/yume233/HachimiMonitor/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/yume233/HachimiMonitor/ci.yml?style=flat-square&labelColor=09090b&label=CI" alt="CI" />
  </a>
  <img src="https://img.shields.io/badge/Windows%2011-x64-18181b?style=flat-square&labelColor=09090b" alt="Platform" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-18181b?style=flat-square&labelColor=09090b" alt="License" />
  </a>
</p>

<p>
  <a href="#预览">预览</a> &nbsp;·&nbsp;
  <a href="#特性">特性</a> &nbsp;·&nbsp;
  <a href="#插件生态">插件</a> &nbsp;·&nbsp;
  <a href="#快速开始">快速开始</a> &nbsp;·&nbsp;
  <a href="#从源码构建">构建</a> &nbsp;·&nbsp;
  <a href="docs/DEVELOPMENT.md">开发文档</a>
</p>

</div>

---

## 预览

<div align="center">

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/images/taskbar.png" alt="文字热度模式" />
      <br />
      <sub><b>文字热度模式</b> · 数值随负载在白 → 黄 → 红之间连续过渡</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/images/taskbar-progress.png" alt="背景进度模式" />
      <br />
      <sub><b>背景进度模式</b> · 百分比项直角半透明绿 → 黄 → 红填充，支持投影与描边</sub>
    </td>
  </tr>
</table>

<br />

<table>
  <tr>
    <td align="center" width="46%" valign="top">
      <img src="docs/images/popover.png" alt="详情浮窗" width="100%" />
      <br />
      <sub><b>详情浮窗</b> · 左键展开，32 柱实时历史曲线、插件卡片与内存 Top 5</sub>
    </td>
    <td align="center" width="54%" valign="top">
      <img src="docs/images/settings.png" alt="设置面板" width="100%" />
      <br />
      <sub><b>设置面板</b> · 监控项混排、字体预览、PawnIO 驱动安装与插件权限管理</sub>
    </td>
  </tr>
</table>

</div>

---

## 特性

| 模块 | 能力说明 |
| :--- | :--- |
| **任务栏挂载** | 以 `GWLP_HWNDPARENT` 绑定 `Shell_TrayWnd` Owner（非 `SetParent`），兼容顶部/底部任务栏、自动隐藏、`Win+D` 显示桌面与 `explorer.exe` 重启自愈；全屏游戏自动避让。 |
| **按需 GPU 渲染** | 仅在数值变化或 240ms `ease-out-quart` 过渡期间请求 VSync 帧（60–240Hz+），静止时 GPU 占用趋近于 0%。 |
| **双指示风格** | 「文字热度」与「背景进度（仅百分比项，绿 → 黄 → 红直角半透明填充）」互斥切换；支持自定义默认文字颜色、投影/描边特效、双行/单行排版、任意本机字体与像素级偏移微调。 |
| **硬件采集** | CPU（占用 / 频率 / 温度）、内存、GPU（NVML + PDH 回退）、网络（`MIB_IF_ROW2` 自动按 1G/2.5G/10G 协商速率计算负载）、磁盘读写；未启用指标跳过采集，Top 5 进程仅浮窗开启时枚举。 |
| **内嵌 PawnIO** | 内置官方签名 [PawnIO](https://pawnio.eu/) 驱动安装包与 `RyzenSMU` / `AMDFamily17` / `IntelMSR` 模块，无需 `WinRing0` 或 HWiNFO 后台即可独立读取 CPU 温度与 RAPL 封装功耗。 |
| **多语言（I18N）** | 扁平 TOML 词条，编译期嵌入并自动回退 `en-US`，内置 `简体中文`、`English` 与 `微软中文 (zh-MS)`。 |

---

## 插件生态

HachimiMonitor 内置进程外沙箱插件系统，插件可扩展任务栏监控项（进入「设置 → 监控项」与内置项自由混排）、气泡详情卡片（32 柱历史曲线 + VSync 动画 + 交互按钮）、独立声明式配置窗口以及限流桌面通知：

- **最小权限与降权隔离**：宿主提权运行时，插件始终通过桌面 Shell 克隆的受限令牌降权启动，不继承管理员权限。
- **Job Object 资源硬限**：限制单插件内存上限（默认 128 MB / 最大 256 MB）与活动进程数，宿主退出或禁用插件时自动清理进程树。
- **共享 Rust SDK**：[`crates/hachimi-plugin-sdk`](crates/hachimi-plugin-sdk) 统一维护 NDJSON 协议类型与 stdio 事件循环，参考实现见 [`examples/plugins/cpu-power`](examples/plugins/cpu-power)。

### 官方插件仓库

独立维护的插件合集仓库：**[yume233/HachimiMonitor-Plugins](https://github.com/yume233/HachimiMonitor-Plugins)**（提供预编译二进制与自动发版 [Releases](https://github.com/yume233/HachimiMonitor-Plugins/releases/latest)）

| 插件名称 | 插件 ID | 功能说明 | 任务栏项 | 源码 / 下载 |
| :--- | :--- | :--- | :--- | :--- |
| **AGY 额度监控** | `agy-quota` | 读取 Antigravity (`agy`) 五小时滚动额度与周额度，支持百分比热度/进度条显示、重置倒计时与高使用率桌面通知 | `A5H` · `AWK` | [源码](https://github.com/yume233/HachimiMonitor-Plugins/tree/main/plugins/agy-quota) · [Releases](https://github.com/yume233/HachimiMonitor-Plugins/releases/latest) |
| **CPU 功耗监控** | `cpu-power` | 通过宿主 PawnIO RAPL 遥测实时监控 CPU 封装功耗（W），支持峰值/均值统计、剪贴板复制与高功耗桌面通知 | `CPW` | [源码](https://github.com/yume233/HachimiMonitor-Plugins/tree/main/plugins/cpu-power) · [Releases](https://github.com/yume233/HachimiMonitor-Plugins/releases/latest) |

完整安全边界、权限清单与协议说明见 [docs/PLUGINS.md](docs/PLUGINS.md)。

---

## 快速开始

1. 从 [Releases](https://github.com/yume233/HachimiMonitor/releases/latest) 下载 `HachimiMonitor.exe` 并双击运行（内置 `requireAdministrator` 清单以访问硬件传感器）。
2. **左键单击**任务栏监控区域展开/收起详情浮窗；点击浮窗右上角「设置」或右键托盘图标进入配置。
3. 如需 CPU 温度与 RAPL 功耗读数，在 **设置 → 硬件与网络** 点击「一键安装驱动」完成内嵌 PawnIO 安装即可。

---

## 从源码构建

### 环境要求

- Windows 10 / 11 (x64)
- Rust stable (`x86_64-pc-windows-msvc`, `rustfmt`, `clippy`)
- Visual Studio Build Tools 2022 + Windows 10/11 SDK（Release 构建需 `fxc.exe` 与 MSVC `cvtres.exe` 在 `PATH` 中）

### 常用命令

```powershell
# 代码格式与静态检查
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings

# 运行全工作区测试（含沙箱插件端到端测试与 SDK 测试）
cargo test --workspace

# 构建主程序 Release（产物：target\release\HachimiMonitor.exe）
cargo build --release
```

---

## 文档

- [docs/PLUGINS.md](docs/PLUGINS.md) — 插件安全模型、权限表、NDJSON 协议与 `hachimi-plugin-sdk` 指南
- [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) — 架构设计、Win32 任务栏挂载与 PawnIO 采集细节
- [CONTRIBUTING.md](CONTRIBUTING.md) — 工作区布局与 PR 检查清单
- [locales/README.md](locales/README.md) — 新增语言翻译指南

## 致谢

- [GPUI](https://www.gpui.rs/) — Zed Industries Rust GPU UI 框架
- [PawnIO](https://github.com/namazso/PawnIO) & [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) — 官方签名硬件访问驱动与传感器模块
- [windows-rs](https://github.com/microsoft/windows-rs) — Rust Win32 API 绑定

## License

- 本项目源码（HachimiMonitor 与 `hachimi-plugin-sdk`）采用 [MIT License](LICENSE) 开源。
- 随程序内嵌的未修改第三方硬件组件遵循其原开源协议：
  - `assets/pawnio/PawnIO_setup.exe`：来自 [namazso/PawnIO](https://github.com/namazso/PawnIO)，采用 **GPL-2.0-or-later**（附带 Device IOCTL Special Exception）；
  - `assets/pawnio/{RyzenSMU,AMDFamily17,IntelMSR}.bin`：来自 [namazso/PawnIO.Modules](https://github.com/namazso/PawnIO.Modules)，采用 **LGPL-2.1**。
- 完整版权声明与上游源码说明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
