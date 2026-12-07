# HachimiMonitor 插件开发与安全规范

HachimiMonitor 采用 **进程外隔离 + 降权受限令牌 + 声明式权限模型** 的插件架构。插件可以为任务栏增加自定义监控项、向弹出气泡页添加卡片，并在「设置 → 插件」中打开独立配置窗口。

---

## 安全模型

由于 `HachimiMonitor.exe` 默认以管理员权限运行（用于访问 PawnIO 硬件驱动），插件系统严格遵循最小权限原则：

1. **进程外隔离**：插件不以 DLL 形式注入主进程，而是以独立子进程通过 `stdin` / `stdout` 的 NDJSON（每行一条 JSON）通信，插件崩溃或超时不会影响主程序。
2. **强制降权启动**：启动插件时，宿主从桌面 Shell 克隆普通用户令牌并经 `CreateRestrictedToken(DISABLE_MAX_PRIVILEGE)` 剥离特权后再启动子进程，**插件绝不继承管理员权限**。
3. **Windows Job Object 资源限制**：
   - `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`：宿主退出或插件禁用时自动清理整棵进程树。
   - `JOB_OBJECT_LIMIT_PROCESS_MEMORY`：单进程默认上限 128 MB（最大 256 MB）。
   - `JOB_OBJECT_LIMIT_ACTIVE_PROCESS`：未授权 `process_spawn` 时严格限制为 `1`，授权后限制为 `8`。
   - 先以 `CREATE_SUSPENDED` 创建并加入 Job，再 `ResumeThread`，消除竞态逃逸窗口。
4. **入口路径校验与环境变量净化**：`entry` 必须为相对路径且 canonicalize 后严格位于该插件目录内（防路径穿越）；仅注入最小必要环境变量。
5. **默认禁用与权限变更重审**：新发现插件默认禁用；用户须在「设置 → 插件」审查风险权限后手动「授权并启用」。若插件更新后新增未授权权限，宿主自动暂停并要求重新确认。
6. **输出裁剪与熔断**：单行响应上限 64 KB、超时 2000ms、单插件最多 6 个任务栏项与 4 张气泡卡片；连续失败 3 次自动熔断。

---

## 目录结构

插件放置于：

```text
%APPDATA%\HachimiMonitor\HachimiMonitor\config\plugins\<plugin_id>\
├── plugin.toml          # 插件清单（必需）
└── my_plugin.exe        # 可执行入口（任意语言编译均可）
```

插件自身持久化配置与隔离数据目录位于：

```text
%APPDATA%\HachimiMonitor\HachimiMonitor\config\plugin_data\<plugin_id>\
└── config.toml          # 宿主配置窗口自动维护
```

---

## `plugin.toml` 清单格式

```toml
id = "example-sensor"                # 2-48 位小写字母、数字、- 或 _
name = "Example Sensor"
version = "0.1.0"
author = "your-name"
description = "自定义监控示例"
entry = "example_sensor.exe"         # 相对于插件目录的路径
args = []
min_interval_ms = 2000               # 宿主强制下限 500ms
max_memory_mb = 128                  # 上限 256MB

permissions = [
  "bar_metrics",
  "popover_cards",
  "custom_settings_window",
  "read_host_metrics",
]

# 可选：声明任务栏监控项（便于用户在设置中单独开关）
[[bar_metrics]]
id = "custom_load"
label = "EXT"
display_name = "外部负载"

# 可选：声明独立配置窗口表单（由宿主安全渲染）
[[settings_schema]]
key = "enabled_alert"
label = "启用高温告警"
description = "超过阈值时标红显示"
kind = "toggle"
default = true

[[settings_schema]]
key = "threshold"
label = "告警阈值"
kind = "number"
default = 75.0
min = 40.0
max = 100.0
step = 5.0

[[settings_schema]]
key = "unit"
label = "温度单位"
kind = "select"
default = "°C"
options = ["°C", "°F"]
```

### 权限清单

| 权限 | 风险等级 | 说明 |
| :--- | :--- | :--- |
| `bar_metrics` | 低 | 向任务栏注册自定义监控项（自动进入「设置 → 监控项」，支持与内置项自由混排） |
| `popover_cards` | 低 | 向弹出气泡页添加自定义卡片（支持 32 柱历史曲线与 VSync 平滑动画） |
| `custom_settings_window` | 低 | 在设置 → 插件页打开声明式配置窗口 |
| `read_host_metrics` | 低 | 在每次 `poll` 时附带只读宿主指标快照（含 CPU 占用/频率/温度/RAPL 功耗、内存、GPU、网络、磁盘） |
| `filesystem_plugin_data` | 低 | 传入 `HACHIMI_PLUGIN_DATA_DIR` 隔离数据目录 |
| `network` | 中 | 声明需要访问网络（UI 中以中风险标识提示用户） |
| `notifications` | 中 | 发送受宿主限流的 Windows 桌面通知（10 秒冷却、每分钟最多 3 条，标题强制带 `[插件名]` 前缀） |
| `clipboard_write` | 中 | 仅在用户主动点击卡片按钮时，允许动作响应通过 `copy_text` 写入剪贴板（上限 4 KB） |
| `process_spawn` | 高 | 允许派生子进程（提升 Job Object 进程数上限，UI 标红提示） |

---

## 使用 Rust SDK（推荐）

仓库内置共享 SDK Crate [`crates/hachimi-plugin-sdk`](../crates/hachimi-plugin-sdk/Cargo.toml)（当前协议版本 `PROTOCOL_VERSION = 1`），统一维护所有 NDJSON 协议结构体与 stdio 事件循环，避免手动维护 JSON 结构产生漂移。

完整参考实现见 [`examples/plugins/cpu-power`](../examples/plugins/cpu-power/src/main.rs)：

```rust
use hachimi_plugin_sdk::{
    HostMetricsView, PluginBarMetric, PluginHandler, PluginPollResponse, run_stdio_plugin,
};
use serde_json::Value;
use std::collections::BTreeMap;

struct MyPlugin;

impl PluginHandler for MyPlugin {
    fn poll(
        &mut self,
        _config: &BTreeMap<String, Value>,
        _host_metrics: Option<&HostMetricsView>,
    ) -> PluginPollResponse {
        PluginPollResponse {
            metrics: vec![PluginBarMetric {
                id: "battery".into(),
                label: "BAT".into(),
                display_name: "电池电量".into(),
                value: "82%".into(),
                heat: 0.2,
                // 仅百分比/占比类监控项填写 0.0..=1.0；非百分比项（温度、功耗、网速等）填 None
                progress: Some(0.82),
            }],
            ..Default::default()
        }
    }
}

fn main() {
    run_stdio_plugin(MyPlugin);
}
```

---

## 通信协议（NDJSON over stdio）

### 宿主 → 插件

每次采样发送一行 JSON 到插件 `stdin`：

```json
{"type":"poll","config":{"threshold":75.0,"unit":"°C"},"host_metrics":{"cpu_usage_pct":12.4,"cpu_power_w":38.6,"ram_usage_pct":45.0}}
```

当用户在配置窗口修改配置时，宿主会发送通知（无需响应）：

```json
{"type":"config_changed","config":{"threshold":80.0,"unit":"°C"}}
```

### 插件 → 宿主

收到 `poll` 后向 `stdout` 输出一行 JSON 并刷新缓冲：

```json
{
  "metrics": [
    {
      "id": "custom_load",
      "label": "EXT",
      "display_name": "外部负载",
      "value": "42%",
      "heat": 0.35,
      "progress": 0.42
    }
  ],
  "cards": [
    {
      "id": "custom_card",
      "title": "外部传感器",
      "headline": "42°C",
      "meta": "阈值 75°C · 正常",
      "progress": 0.42,
      "heat": 0.35,
      "sparkline_value": 42.0,
      "actions": [
        { "id": "refresh", "label": "刷新" },
        { "id": "copy", "label": "复制" }
      ]
    }
  ],
  "notifications": [
    {
      "title": "温度偏高",
      "body": "外部传感器达到 82°C",
      "level": "warn"
    }
  ]
}
```

### 气泡卡片点击动作

当用户点击某张插件卡片上的按钮时，宿主向插件 `stdin` 发送：

```json
{"type":"action","card_id":"custom_card","action_id":"copy","config":{"threshold":75.0}}
```

插件向 `stdout` 返回一行 JSON：

```json
{
  "message": "已复制到剪贴板",
  "copy_text": "42°C",
  "refresh_now": false,
  "notify": {
    "title": "操作完成",
    "body": "已复制最新读数",
    "level": "info"
  }
}
```

- `message`：在卡片上短暂显示 3.5 秒的轻提示（≤ 48 字符）。
- `copy_text`：需已授权 `clipboard_write`，且只在用户点击动作时由宿主安全写入剪贴板。
- `refresh_now`：设为 `true` 时宿主会立刻对该插件执行一次 `poll` 刷新数据。
- `notify`：需已授权 `notifications`，受同一防刷屏限流保护（`level` 可选 `info` / `warn` / `error`）。

### 任务栏进度条模式说明

- 当用户在「外观与字体」切换为 **背景进度** 模式时，宿主仅对设置了 `progress: Some(0.0..=1.0)` 的百分比项（或旧版未填 `progress` 但 `value` 以 `%` 结尾的项）绘制直角半透明绿→黄→红进度条。
- 颜色、透明度、文字颜色与投影/描边特效均由宿主统一控制，不开放插件覆写，以保持任务栏视觉风格一致。

---

## `HostMetricsView` 字段参考

当插件已获批 `read_host_metrics` 权限时，宿主每次 `poll` 会在 `host_metrics` 中附带以下只读字段（缺省或硬件不可用时为 `null`）：

| 字段 | 类型 | 单位 / 说明 |
| :--- | :--- | :--- |
| `cpu_usage_pct` | `f32` | CPU 总占用率（`0.0..=100.0`，%） |
| `cpu_freq_ghz` | `Option<f32>` | CPU 当前频率（GHz） |
| `cpu_temp_c` | `Option<f32>` | CPU 温度（°C，来自 PawnIO） |
| `cpu_power_w` | `Option<f32>` | CPU 封装功耗（W，来自 PawnIO RAPL） |
| `ram_usage_pct` | `f32` | 内存占用率（`0.0..=100.0`，%） |
| `ram_used_gb` | `f32` | 已用内存（GB） |
| `ram_total_gb` | `f32` | 总物理内存（GB） |
| `gpu_usage_pct` | `Option<f32>` | GPU 占用率（%） |
| `gpu_temp_c` | `Option<f32>` | GPU 温度（°C） |
| `gpu_power_w` | `Option<f32>` | GPU 功耗（W） |
| `net_up_bps` | `f64` | 当前上行速率（Bytes/s） |
| `net_down_bps` | `f64` | 当前下行速率（Bytes/s） |
| `disk_read_bps` | `f64` | 物理磁盘读取速率（Bytes/s） |
| `disk_write_bps` | `f64` | 物理磁盘写入速率（Bytes/s） |

---

## 沙箱环境变量契约

为避免泄露用户敏感令牌或凭据，宿主**不会**继承完整系统环境变量，仅向插件进程注入最小集合：

| 环境变量 | 说明 |
| :--- | :--- |
| `SystemRoot` / `WINDIR` / `TEMP` / `TMP` / `ComSpec` | Windows 基础运行时所需的系统变量 |
| `HACHIMI_PLUGIN_ID` | 当前插件的 `id` |
| `HACHIMI_GRANTED_PERMISSIONS` | 已授权权限的逗号分隔列表（例如 `bar_metrics,popover_cards`） |
| `HACHIMI_PLUGIN_DATA_DIR` | 插件专属数据目录（**仅在授权 `filesystem_plugin_data` 时注入**） |

---

## 从零开发与调试流程

### 1. 构建并安装（以 Rust 为例）

1. 新建二进制 Crate，并在 `Cargo.toml` 中引入 `hachimi-plugin-sdk`（仓库内使用相对路径，独立仓库可通过 git 依赖引入）：
   ```toml
   [dependencies]
   hachimi-plugin-sdk = { git = "https://github.com/yume233/HachimiMonitor", package = "hachimi-plugin-sdk" }
   serde_json = "1.0"
   ```
2. 实现 `PluginHandler` 并在 `main()` 中调用 `run_stdio_plugin(...)`，构建 Release 二进制：
   ```powershell
   cargo build --release
   ```
3. 在 `%APPDATA%\HachimiMonitor\HachimiMonitor\config\plugins\<plugin_id>\` 下放入编译产物与 `plugin.toml`。
4. 打开主程序 **设置 → 插件**，点击 **重新扫描**，核对权限后点击 **授权并启用**。

### 2. 脱离主程序进行本地 CLI 调试

插件是纯 stdio NDJSON 程序，无需启动主程序即可在 PowerShell 中直接冒烟验证：

```powershell
# 测试 poll 响应
'{"type":"poll","config":{"tdp_w":105},"host_metrics":{"cpu_power_w":48.2}}' | .\my_plugin.exe

# 测试气泡卡片按钮回调
'{"type":"action","card_id":"cpu_power_card","action_id":"copy","config":{}}' | .\my_plugin.exe
```

确认每输入一行 JSON 都会**立刻**输出一行合法 JSON（无多余日志混入 `stdout`），即满足协议要求。

### 3. 使用其他语言开发（Go / Python / C# 等）

只要可执行文件满足以下三条约束即可，不限编程语言：
- 从 `stdin` 按行读取 UTF-8 JSON，收到 `poll` 或 `action` 后向 `stdout` 写出**单行** JSON 并立即 `flush`；
- 收到 `config_changed` 时更新内部状态，**不要**向 `stdout` 写响应；
- 切勿向 `stdout` 打印调试日志（宿主会把 `stdout`/`stderr` 当作协议行解析，非 JSON 行会导致解析失败）。

---

## 常见排障

| 现象 | 常见原因与排查方式 |
| :--- | :--- |
| 状态显示 **清单无效** | `id` 包含大写或非法字符、`entry` 指向插件目录外（或文件不存在）、`plugin.toml` 语法错误。 |
| 状态显示 **待确认权限** | 插件首次启用或更新后在 `plugin.toml` 新增了权限，需在「设置 → 插件」重新点击 **授权并启用**。 |
| 状态显示 **异常已熔断** | 连续 3 次请求超时（> 2000ms）、进程崩溃或输出非法 JSON。常见原因是忘记 `stdout.flush()` 或向 `stdout` 打印了日志。修复后在插件页点击 **重试**。 |
| `copy_text` / `notify` 不生效 | 未在 `plugin.toml` 声明对应权限（`clipboard_write` / `notifications`），或通知触发了 10 秒冷却 / 每分钟 3 条限流。 |
| 任务栏里没看到进度条 | 确认用户已切换为「背景进度」模式，且 `PluginBarMetric.progress` 已显式返回 `Some(0.0..=1.0)`。 |
