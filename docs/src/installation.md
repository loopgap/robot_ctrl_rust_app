# 安装指南

## 系统要求

- Windows x64
- macOS Apple silicon 或 Intel
- Debian / Ubuntu amd64，需满足 DEB 中声明的运行时依赖

Release 工作流在对应平台的 GitHub Actions runner 上构建和验收。较早系统版本的兼容性需要另行验证。

## 安装预编译版本

下载对应的发布包和 `checksums-sha256.txt`，核对文件的 SHA-256 后再安装。下列示例使用 `0.3.1`。

- Windows x64 可运行 `robot_control_suite_0.3.1_windows_x64-setup.exe`，或解压 `robot_control_suite_0.3.1_windows_x64_portable.zip` 后启动任一程序。默认进入 GPUI 工作台，使用 `--classic` 可直接打开完整编辑器。
- Debian / Ubuntu amd64 可运行 `sudo apt install ./robot_control_suite_0.3.1_amd64.deb`，卸载时使用 `sudo apt remove robot-control-suite`。
- macOS 可解压 `robot_control_suite_0.3.1_macos_universal.tar.gz`，运行 `./robot_control_rust` 或 `./rust_tools_suite`。包内三个程序均包含 Apple silicon 与 Intel 架构。

Windows 发行包包含四个程序：`robot_control_rust.exe`、`rust_tools_suite.exe`、`rust_tools_suite_cli.exe` 和 `robot_control_mcp.exe`。前两个是 GUI 入口；`--help`、`connect` 和 `doctor` 等工具命令使用 `rust_tools_suite_cli.exe`。Linux 与 macOS 包含三个程序，工具套件的 GUI 与 CLI 共用 `rust_tools_suite`。所有平台都携带离线帮助，MCP 入口使用 `robot_control_mcp --stdio`（Windows 带 `.exe` 后缀）。

## 构建依赖

从源码构建时使用 Rust stable，工作区声明的最低版本为 1.89。

### Windows

- Visual Studio Build Tools
- Windows SDK

### Debian / Ubuntu

```bash
sudo apt update
sudo apt install build-essential pkg-config libudev-dev libgtk-3-dev dpkg-dev
```

### macOS

```bash
xcode-select --install
```

## 本地构建

```powershell
cargo build --locked --release --workspace
```

### Windows 发行包与离线手册

安装 Go 和 mdBook 后，在仓库根目录运行下列命令。打包任务会分别构建 GUI 与 CLI 入口，生成含手册的便携 ZIP 和 IExpress 安装包。

```powershell
go -C scripts/go/rusktask run . package-windows-assets
go -C scripts/go/rusktask run . package-windows-installer --prefer-iexpress
```

普通安装包任务优先使用 NSIS，安装到 `Program Files` 时需要管理员权限，并提供卸载程序。IExpress 默认安装到 `%LOCALAPPDATA%\Robot Control Suite`，不注册卸载程序；移除时应先退出应用，再手动删除该安装目录中的程序与帮助文件。离线内容及在线回退规则见[本地帮助页说明](local-help.md)。

## Linux 验证点

- 合并发行包安装后的程序位于 `/usr/bin/`，可运行 `rust_tools_suite --help`、`robot_control_rust --version` 和 `robot_control_mcp --stdio`。
- 合并发行包的帮助入口为 `/usr/share/rust-tools-suite/help_index.html`，完整手册位于同目录的 `docs/book/index.html`。
- Linux 发布包由 Release 工作流生成，安装包名为 `robot-control-suite`；旧的独立工具套件打包脚本不作为当前发布入口。中文字体和桌面交互需在图形会话中检查。
