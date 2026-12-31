# 配置参考

## 构建工具链

Windows 默认桌面构建的锁定依赖 `smol_str 0.3.7` 要求 Rust 1.89 或更高版本。本机验证环境使用 Rust 1.101.0（`x86_64-pc-windows-msvc`）。

## 桌面启动方式

Windows 默认构建启用 `gpui`，启动时显示 GPUI 0.3 工作台。机器人控制程序可在工作台监测电流和选择串口，工具套件可处理剪贴板或文件中的文本。协议分析、JWT 检查和 AT32 Bootloader 操作在各自的专业界面中进行。

从工作台切换到专业界面会保留当前状态。直接关闭窗口会结束会话。要返回工作台，请重新启动程序。

在 Windows 默认构建中，可在程序名后加 `--classic` 直接进入专业界面。使用 Cargo 时，在仓库根目录运行相应命令。

```powershell
cargo run -p robot_control_rust --bin robot_control_rust -- --classic
cargo run -p rust_tools_suite -- --classic
```

其他平台或关闭 `gpui` 的桌面构建默认进入专业界面。工具套件的命令行模式由 `cli` 特性启用。机器人 MCP 服务使用独立的 `robot_control_mcp --stdio` 入口。

## `robot_control_rust`

当前主要依赖：

- `eframe 0.31`
- `egui 0.31`
- `egui_plot 0.31`
- `serialport 4.8`
- `serde / serde_json`
- `chrono`
- `tracing`
- `ureq 3`

配置主要通过应用内偏好持久化保存，重点包括：

- 语言
- 主题
- UI 缩放
- 连接参数
- 更新检查参数

## `rust_tools_suite`

偏好持久化字段：

- `language`
- `dark_mode`
- `ui_scale_percent`
- `workflow_drawer_open`
- `active_tool_key`

典型保存路径：

- Windows: `%APPDATA%/rust_tools_suite/preferences.json`
- macOS: `~/Library/Application Support/rust_tools_suite/preferences.json`
- Linux: `~/.config/rust_tools_suite/preferences.json`

## 环境变量

- `RUST_LOG`
- `LLM_API_KEY`（主应用可选）
