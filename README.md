<div align="center">

<img src="assets/logo.png" width="96" height="96" alt="HachimiMonitor Logo" />

# HachimiMonitor

轻量级 Windows 11 任务栏系统监控工具，使用 **Rust + GPUI** 编写。

[![CI](https://github.com/yume233/HachimiMonitor/actions/workflows/ci.yml/badge.svg)](https://github.com/yume233/HachimiMonitor/actions/workflows/ci.yml)
[![Release](https://github.com/yume233/HachimiMonitor/actions/workflows/release.yml/badge.svg)](https://github.com/yume233/HachimiMonitor/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

</div>

---

## 为什么做这个

Windows 11 砍掉了传统任务栏 DeskBand，很多老牌监控工具要么依赖已过时的 `WinRing0` 驱动（容易被 Defender 查杀或触发游戏反作弊），要么界面渲染模糊、动效生硬。

**HachimiMonitor** 直接用 Zed 的 GPU 渲染框架 **GPUI** 配合原生 Win32 API 写成：单文件运行、静止零开销、动画跟随显示器原生刷新率，专为 Windows 11 顶部/底部任务栏打磨。

## 功能

- **任务栏纯文字悬浮**：自动贴合系统托盘左侧或任务栏最左侧，无多余边框，兼容顶部与底部任务栏、多档 DPI 缩放与深浅色任务栏自动反色；绑定任务栏 Owner，不惧点击任务栏、右键菜单与 `Win+D` 显示桌面。
- **监控指标自由勾选与排序**：CPU 占用 / 频率 / 温度、内存、GPU 占用 / 显存 / 温度 / 功耗、网络上传 / 下载、磁盘读写；未勾选的项直接跳过采集。
- **连续热力变色（白 → 黄 → 红）**：负载或温度升高时文字平滑过渡变色；网卡速率会自动读取 `MIB_IF_ROW2` 当前协商带宽（1G / 2.5G / 10G 等），按实际链路占用比例变色。
- **独立 CPU 温度读取**：内嵌官方签名 [PawnIO](https://pawnio.eu/) 驱动安装包及 `RyzenSMU`（AMD Zen 1–5）/ `IntelMSR` 模块，无需常驻 HWiNFO 等第三方软件。
- **VSync 丝滑动画**：状态栏数值、详情浮窗展开及 32 柱历史图表均按显示器原生刷新率（60 / 120 / 144 / 240Hz+）做 `ease-out` 插值，过渡结束即停止请求帧，空闲时 GPU 占用趋近于 0。
- **细节可调**：自定义任意本机已安装字体（带实时预览）、双行/单行排版、水平与垂直 1px 微调、全屏游戏自动隐藏、失焦自动收起详情浮窗、计划任务静默管理员开机自启。
- **多语言（I18N）**：内置 `简体中文`、`English`，以及整活彩蛋 **`微软中文 (zh-MS)`**（*坐和放宽，滚回到以前的版本*）。

## 快速开始

1. 前往 [Releases](https://github.com/yume233/HachimiMonitor/releases/latest) 下载 `HachimiMonitor.exe`（单文件，免安装）。
2. 直接双击运行（程序内置 `requireAdministrator` 清单以访问硬件传感器）。
3. **左键单击**任务栏监控区域可展开详情浮窗；点击浮窗右上角「设置」或右键系统托盘图标可打开设置面板。
4. 如需读取 CPU 温度，在 **设置 → 硬件与网络** 点击「一键安装驱动」安装内嵌的官方签名 PawnIO 驱动即可。

## 从源码构建

### 环境要求

- Windows 10 / 11 (x64)
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools 2022（含 Windows 10/11 SDK，Release 构建需要 SDK 中的 `fxc.exe` 预编译 GPUI HLSL 着色器）

### 编译命令

```powershell
# 运行单元测试
cargo test

# 构建 Release（确保 Windows SDK 的 x64 目录在 PATH 中，用于查找 fxc.exe）
cargo build --release
```

产物位于 `target\release\HachimiMonitor.exe`。

## 文档与贡献

- 架构说明、Win32 任务栏挂载原理与二次开发指南请见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。
- 欢迎补充更多语言翻译，详见 [locales/README.md](locales/README.md)。

## 开源致谢

- [GPUI](https://www.gpui.rs/) — Zed Industries 开源的 Rust GPU 界面框架
- [PawnIO](https://github.com/namazso/PawnIO) & [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) — 现代安全签名硬件访问驱动与模块
- [windows-rs](https://github.com/microsoft/windows-rs) — Rust 官方 Win32 绑定

## License

[MIT](LICENSE)
