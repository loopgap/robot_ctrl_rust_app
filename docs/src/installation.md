# 安装指南

## 系统要求

- Windows 10+
- macOS 10.15+
- Ubuntu 20.04+（Debian / Ubuntu 系）

## 安装预编译版本

下载对应的发布包和 `checksums-sha256.txt`，核对文件的 SHA-256 后再安装。下列示例使用 `0.3.1`。

- Windows x64 可运行 `robot_control_suite_0.3.1_windows_x64-setup.exe`，或解压 `robot_control_suite_0.3.1_windows_x64_portable.zip` 后启动任一程序。默认进入 GPUI 工作台，使用 `--classic` 可直接打开完整编辑器。
- Debian / Ubuntu amd64 可运行 `sudo apt install ./robot_control_suite_0.3.1_amd64.deb`，卸载时使用 `sudo apt remove robot-control-suite`。
- macOS 可解压 `robot_control_suite_0.3.1_macos_universal.tar.gz`，运行 `./robot_control_rust` 或 `./rust_tools_suite`。两个程序均支持 Apple silicon 与 Intel。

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

### Windows 离线手册

安装 Go 和 mdBook 后，在仓库根目录复用上一步构建的程序。下列命令分别生成含手册的便携 ZIP 和 IExpress 安装包。

```powershell
go -C scripts/go/rusktask run . package-windows-assets --skip-build
go -C scripts/go/rusktask run . package-windows-installer --prefer-iexpress --skip-build
```

IExpress 默认安装到 `%LOCALAPPDATA%\Robot Control Suite`。普通安装包任务优先使用 NSIS，安装到 `Program Files` 时需要管理员权限。离线内容及在线回退规则见[本地帮助页说明](local-help.md)。

## 单独构建工具套件的 Linux Debian 包

构建：

```bash
chmod +x rust_tools_suite/packaging/package_deb.sh
./rust_tools_suite/packaging/package_deb.sh
```

安装：

```bash
sudo dpkg -i dist/debian/rust-tools-suite_<version>_amd64.deb
```

卸载：

```bash
sudo dpkg -r rust-tools-suite
```

## Linux 验证点

- `rust_tools_suite --help`
- `robot_control_rust --version`
- `/usr/share/applications/*.desktop`
- `/usr/share/icons/hicolor/scalable/apps/*.svg`
- 中文字体 fallback 正常
