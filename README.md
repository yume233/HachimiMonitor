<div align="center">

<img src="assets/logo.png" width="88" height="88" alt="HachimiMonitor" />

# HachimiMonitor

**轻量、原生、零边框的 Windows 11 任务栏系统监控工具**

基于 Rust 与 Zed 的 GPU 界面框架 [GPUI](https://www.gpui.rs/) 构建，单文件运行，动画跟随显示器原生刷新率。

<p>
  <a href="https://github.com/yume233/HachimiMonitor/releases/latest">
    <img src="https://img.shields.io/github/v/release/yume233/HachimiMonitor?style=flat-square&color=18181b&labelColor=09090b&label=Release" alt="Release" />
  </a>
  <a href="https://github.com/yume233/HachimiMonitor/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/yume233/HachimiMonitor/ci.yml?style=flat-square&labelColor=09090b&label=CI" alt="CI" />
  </a>
  <img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-18181b?style=flat-square&labelColor=09090b" alt="Platform" />
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-18181b?style=flat-square&labelColor=09090b" alt="License" />
  </a>
</p>

<p>
  <a href="#预览">预览</a> &nbsp;·&nbsp;
  <a href="#特性">特性</a> &nbsp;·&nbsp;
  <a href="#快速开始">快速开始</a> &nbsp;·&nbsp;
  <a href="#从源码构建">源码构建</a> &nbsp;·&nbsp;
  <a href="docs/DEVELOPMENT.md">开发文档</a>
</p>

</div>

---

## 预览

<div align="center">

<p>
  <img src="docs/images/taskbar.png" alt="任务栏嵌入效果" />
  <br />
  <sub>任务栏纯文字悬浮 · 自动贴合托盘左侧，兼容顶部/底部任务栏与深浅色系统主题</sub>
</p>

<br />

<table>
  <tr>
    <td align="center" width="46%" valign="top">
      <img src="docs/images/popover.png" alt="Bento 详情浮窗" width="100%" />
      <br />
      <sub><b>详情浮窗</b> · 左键任务栏展开，实时 32 柱历史曲线与内存 Top 5</sub>
    </td>
    <td align="center" width="54%" valign="top">
      <img src="docs/images/settings.png" alt="设置面板" width="100%" />
      <br />
      <sub><b>设置面板</b> · 内置 PawnIO 驱动一键安装、字体实时预览与网卡选择</sub>
    </td>
  </tr>
</table>

</div>

---

## 为什么做这个

Windows 11 移除了传统任务栏 DeskBand。现有的监控工具要么依赖已停止维护、容易被 Defender 查杀或触发游戏反作弊的 `WinRing0` 驱动，要么在高刷与高 DPI 屏幕上渲染发糊、常驻开销偏高。

**HachimiMonitor** 直接以原生 Win32 API 挂载任务栏 Owner，配合 GPUI 在 GPU 侧按需渲染：

- **静止零开销**：状态栏与图表仅在数值变动或动画过渡期间请求帧，静止时 GPU 占用趋近于 0%。
- **原生高刷动画**：数值平滑过渡、浮窗展开与历史曲线均绑定显示器 VSync（60 / 120 / 144 / 240Hz+）。
- **干净独立**：单文件便携，内置官方签名驱动与模块，无需常驻 HWiNFO 等第三方后台。

---

## 特性

| 维度 | 说明 |
| :--- | :--- |
| **任务栏融合** | 无边框纯文字悬浮，支持左/右停靠、双行/单行排版、1px 级水平与垂直微调；绑定 `Shell_TrayWnd` Owner，点击任务栏、右键菜单或 `Win+D` 显示桌面均不闪烁、不遮挡。 |
| **按需采集** | 支持 CPU（占用 / 频率 / 温度）、内存、GPU（占用 / 显存 / 温度 / 功耗）、网络（上行 / 下行）、磁盘读写，可自由勾选与排序，未启用的指标直接跳过采集。 |
| **连续热力着色** | 负载、温度与带宽占用按连续色阶（白 → 黄 → 红）平滑过渡；网卡通过 `MIB_IF_ROW2` 自动读取当前协商链路速率（1G / 2.5G / 10G 等）计算负载比例。 |
| **独立 CPU 温度** | 内嵌官方签名 [PawnIO](https://pawnio.eu/) 驱动安装包与 `RyzenSMU`（AMD Zen 1–5）/ `IntelMSR` 模块，设置内一键安装即可独立读取，支持温度偏移校准。 |
| **细节与体验** | 本机任意字体实时预览切换、全屏游戏自动隐藏、详情浮窗失焦自动收起、基于计划任务的静默管理员开机自启。 |
| **多语言（I18N）** | 基于 TOML 的开放式翻译表，内置 `简体中文`、`English` 以及彩蛋语言 **`微软中文 (zh-MS)`**（*坐和放宽，滚回到以前的版本*）。 |

---

## 快速开始

1. 前往 [Releases](https://github.com/yume233/HachimiMonitor/releases/latest) 下载 `HachimiMonitor.exe`（单文件，免安装）。
2. 双击启动。程序内置 `requireAdministrator` 清单以访问底层硬件传感器。
3. **左键单击**任务栏监控区域展开/收起详情浮窗；点击浮窗右上角「设置」或右键系统托盘图标进入设置。
4. 如需显示 CPU 温度，打开 **设置 → 硬件与网络**，点击「一键安装驱动」完成内嵌 PawnIO 驱动安装即可。

---

## 从源码构建

### 环境要求

- Windows 10 / 11 (x64)
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools 2022（含 Windows 10/11 SDK，Release 构建需要 SDK 中的 `fxc.exe` 编译 GPUI HLSL 着色器）

### 编译与测试

```powershell
# 运行单元测试
cargo test

# 构建 Release（确保 Windows SDK 的 x64 目录在 PATH 中）
cargo build --release
```

构建产物位于 `target\release\HachimiMonitor.exe`。

---

## 文档与参与

- **架构与开发**：Win32 任务栏挂载机制、PawnIO 传感器调用与项目结构详见 [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md)。
- **贡献翻译**：新增语言只需添加一个 `.toml` 文件，详见 [locales/README.md](locales/README.md)。

## 开源致谢

- [GPUI](https://www.gpui.rs/) — Zed Industries 开源的 Rust GPU 界面框架
- [PawnIO](https://github.com/namazso/PawnIO) & [PawnIO.Modules](https://github.com/namazso/PawnIO.Modules) — 现代安全签名硬件访问驱动与传感器模块
- [windows-rs](https://github.com/microsoft/windows-rs) — Rust 官方 Win32 API 绑定

## License

本项目基于 [MIT License](LICENSE) 开源。
