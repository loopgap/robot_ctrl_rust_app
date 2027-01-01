# rust_serial Workspace (Intelligent & High-Performance Edition)

> ⚠️ **重要规范提示**：本工作区的所有开发、功能拓展及维护必须严格遵守根目录下的 [**`route.md`**](route.md) 开发路线与规范文档。该文档定义了目录分类、验证规则、自动化流转及各子项目的关联标准，是项目工程化的”宪法”。机器可执行的治理约束详见 [**`CONTRIBUTING.md`**](CONTRIBUTING.md)。

[![CI](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/ci.yml/badge.svg)](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/ci.yml)
[![Security Audit](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/audit.yml/badge.svg)](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/audit.yml)
[![Release](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/release.yml/badge.svg)](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/release.yml)

本仓库是一个统一的、**极致性能与高度智能化的** Rust 串行设备工作区，包含机器人控制主应用、统一入口的桌面工具套件，以及在线文档与发布自动化。

工作流的最高目标是：**统一覆盖、严格阻断、智能修复、极致性能**。

## 🌟 最新核心特性 (Features)

- **跨平台支持**：主应用与工具套件支持 Windows、Linux 和 macOS，提供无阻塞通信、文件 I/O 与串口枚举。发行包的架构与系统依赖见[安装指南](docs/src/installation.md)。
- **无阻塞的并发通信基架 (Non-blocking I/O)**：通过 `ConnectionProvider` 统一收拢协议层，利用 `std::sync::mpsc` 与 `thread::spawn` 将计算与通信从 UI 渲染帧中完全剥离，界面响应刷新再创新高。
- **智能 Git 工作流**：`rusktask smart-bump` 支持 SemVer 升号、annotated tag 和发布说明草稿生成。
- **桌面工作台**　从 0.3.1 起，两款应用在 Windows 上默认打开 GPUI 工作台。串口监测和常用文本处理可在工作台完成。专业功能在 egui 界面中继续使用当前状态。其他平台和未启用 `gpui` 的桌面构建直接打开专业界面。
- **统一桌面工具套件**：`rust_tools_suite` 聚合 11 款高频工具，提供双语界面、响应式布局、文件导入导出与闭环流程面板。
- **纯 Rust 协议核心**：控制引擎的协议解析以纯 Rust 标准库实现，无外部 C 依赖，无需动态库或 FFI 桥接。
- **高效协议解包**：基于纯 Rust 的分帧与缓冲实现，无第三方解析器或跨线程框架绑定。

## 子目录导航

- `robot_control_rust`
  机器人控制主应用源码（workspace crate）。

- `rust_tools_suite`
  聚合工具套件源码（workspace crate）。

- `crates/desktop_ui`
  两款应用共享的 GPUI 窗口与界面组件。

- `docs`
  使用 `mdBook` 生成的在线交互式说明站点，覆盖安装、操作、发布与排障。
  另外保留 `docs/help/index.html` 作为桌面程序“文档”菜单优先打开的本地 HTML 帮助页；它不替代 mdBook 首页。

## 智能化开发工作流

### GitHub Actions

| 工作流 | 触发条件 | 智能特性概览 |
|--------|----------|------|
| **CI** | PR / push 到 `main`/`develop` | Workspace 校验、格式、Clippy、测试、文档全量阻断（失败即终止，不自动回推） |
| **Security Audit** | 每周一 / 依赖变更 / 手动触发 | `cargo-audit` 与 `cargo-deny` 严格门禁 |
| **Release** | 推送 `v*.*.*` 标签或手动运行 | 构建 Windows 安装包和便携 ZIP、Linux DEB、macOS 双架构压缩包。预演将产物和 SHA-256 清单保存在 Actions，正式发布使用已有标签。 |

### 本地终端与交互测试

Windows 默认桌面构建请使用 Rust 1.89 或更高版本。0.3.1 的本机验证环境为 Rust 1.101.0（MSVC x64）。

```powershell
# Windows PowerShell
.\scripts\task.ps1 ci-local

# 在仓库根目录分别启动桌面程序，命令末尾加 -- --classic 可直接进入专业界面
cargo run -p robot_control_rust --bin robot_control_rust
cargo run -p rust_tools_suite
```

## 失败后的建议格式与智能修复

所有阻断型检查都应该输出以下五项内容：

- `问题摘要`
- `建议命令 / Auto-fix 执行指令`
- `修改方向`
- `如需继续排查先看哪里`
- `[如果命中了特征库] 直通智能排查文档 (mdBook) 的 URL 链接`

## Git Hooks

运行 `.\scripts\task.ps1 go-install-hooks` 安装本地钩子。卸载可执行 `cd scripts/go/rusktask; go run . install-hooks --uninstall`。

## 发布流程

1. 在 `develop` 分支同步根 `Cargo.toml`、`Cargo.lock` 和对应版本的发布说明。
2. 运行 `.\scripts\task.ps1 preflight`，据实填写验证记录。预演可用 `--mode draft` 检查说明结构，正式发布前按下方清单执行 `--mode release` 校验。
3. 将通过检查的提交推送到 `develop`。运行 `gh workflow run release.yml --ref develop -f tag_name=v0.3.1 -f rehearsal=true`，按实际版本替换标签名。预演使用触发时的提交，跳过正式版和草稿发布。正式发布时，向远端推送指向已验证提交的版本标签。
4. 预演时在 Actions 下载产物并按下方清单核验安装包与校验文件；正式发布后再核对 Release 页面。各平台包均包含 CLI、MCP 入口和离线帮助，安装与运行检查范围见[发布操作手册](docs/src/operations-release.md)。

## Release 发布验证清单

当发布标签为 `vX.Y.Z` 时，至少完成以下核验：

1. 校验 Tag 归属：发布 tag 必须可追溯到 `origin/develop`。
2. 在仓库根目录执行 `go -C scripts/go/rusktask run . release-notes validate --file ../../../release_notes/RELEASE_NOTES_vX.Y.Z.md --mode release` 校验发布说明。
3. 校验资产完整性（**严禁发布无用源代码包，必须包含编译产物与安装程序**）：
   - `robot_control_suite_*_windows_x64-setup.exe` (Windows 安装程序)
   - `robot_control_suite_*_windows_x64_portable.zip` (Windows 免安装便携包)
   - `robot_control_suite_*_amd64.deb` (Debian/Ubuntu 安装包)
   - `robot_control_suite_*_macos_universal.tar.gz` (macOS 压缩包)
   - `checksums-sha256.txt` (全产物 SHA256 校验和清单)
4. 下载并对比 SHA256，确保与 `checksums-sha256.txt` 一致。

发布失败可用以下命令回滚：

```powershell
.\scripts\task.ps1 smart-rollback -RollbackTag vX.Y.Z -RollbackDeleteRemoteTag -RollbackDeleteLocalTag -RollbackRevertLastCommit -RollbackPushRevert -RollbackNoVerify
```
