# Release 工件规范 / Release Artifacts Specification

> 本文档定义了 Robot Control Suite 发布的标准工件格式、命名规范和质量门禁。
> 所有 Release 必须遵循此规范。

---

## 1. 版本命名规范 / Version Naming

| 格式 | 示例 | 说明 |
|------|------|------|
| `vMAJOR.MINOR.PATCH` | `v0.3.1` | 正式版本 |
| `vMAJOR.MINOR.PATCH-PRERELEASE` | `v0.3.1-beta.1` | 预发布版本 |

**语义化版本 (SemVer):**
- **MAJOR**: 不兼容的 API 变更
- **MINOR**: 向后兼容的功能新增
- **PATCH**: 向后兼容的问题修复

---

## 2. 工件列表 / Artifact List

每个 Release 必须包含以下工件：

### 2.1 Windows 工件

| 工件类型 | 命名格式 | 说明 |
|----------|----------|------|
| **Windows 安装包** | `robot_control_suite_{VERSION}_windows_x64-setup.exe` | 优先使用 NSIS；缺少 NSIS 或指定 `--prefer-iexpress` 时使用 IExpress |
| **便携版 ZIP** | `robot_control_suite_{VERSION}_windows_x64_portable.zip` | 无需安装的便携版本 |

NSIS 提供安装向导和卸载程序，卸载时移除本次安装清单中的文件并保留用户额外添加的文件。IExpress 默认安装到 `%LOCALAPPDATA%\Robot Control Suite`，没有注册卸载程序；验收时检查安装与手动移除，不将手动移除记录为卸载程序验证。解出的 IExpress `install.ps1` 支持 `-InstallDir <目录> -NoLaunch`，可在隔离目录验证安装而不启动 GUI。

### 2.2 Linux 工件

| 工件类型 | 命名格式 | 说明 |
|----------|----------|------|
| **DEB 安装包** | `robot_control_suite_{VERSION}_amd64.deb` | Debian/Ubuntu 系统安装包 |

### 2.3 macOS 工件

| 工件类型 | 命名格式 | 说明 |
|----------|----------|------|
| **通用压缩包** | `robot_control_suite_{VERSION}_macos_universal.tar.gz` | 三个程序均经 `lipo -verify_arch arm64 x86_64` 检查，包含 Apple silicon 与 Intel 架构 |

### 2.4 校验文件

| 工件类型 | 命名格式 | 说明 |
|----------|----------|------|
| **SHA256 校验** | `checksums-sha256.txt` | 包含所有工件的 SHA256 校验和 |

Windows 的安装包与便携包均包含四个程序：`robot_control_rust.exe`、GUI 入口 `rust_tools_suite.exe`、CLI 入口 `rust_tools_suite_cli.exe` 和 `robot_control_mcp.exe`。Linux 与 macOS 包含 `robot_control_rust`、启用 CLI 的 `rust_tools_suite` 和 `robot_control_mcp` 三个程序。所有平台均包含离线帮助；Linux 程序安装到 `/usr/bin/`，帮助安装到 `/usr/share/rust-tools-suite/`；Windows 与 macOS 的帮助放在程序同级。

---

## 3. 工件命名规则 / Naming Convention

文件名中的 `{VERSION}` 取自版本标签，去掉开头的 `v`，保留预发布后缀。以下示例使用 `v0.3.1`。

```
robot_control_suite_0.3.1_windows_x64-setup.exe
robot_control_suite_0.3.1_windows_x64_portable.zip
robot_control_suite_0.3.1_amd64.deb
robot_control_suite_0.3.1_macos_universal.tar.gz
checksums-sha256.txt
```

---

## 4. Quality Gates / 质量门禁

### 4.1 发布前检查

| 检查项 | 命令/工具 | 通过标准 |
|--------|-----------|----------|
| 代码格式 | `cargo fmt --all -- --check` | 0 errors |
| 静态分析 | `cargo clippy --locked --workspace --all-targets -- -D warnings` | 0 warnings |
| 单元测试 | `cargo test --locked --workspace` | 全部通过 |
| 文档构建 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps` | 0 warnings |
| 安全审计 | `cargo audit` | 0 vulnerabilities |
| 依赖策略 | `cargo deny check` | 0 errors |
| Release Notes | `rusktask release-notes validate --file <path> --mode release` | 内容有效且已勾选 preflight |

### 4.2 产物验证

预演先执行包内容与不接硬件的接口检查；正式发布后再核对上传工件。

| 检查项 | 说明 |
|--------|------|
| 工件完整性 | 所有预期工件均已上传 |
| 校验和验证 | SHA256 与 checksums-sha256.txt 匹配 |
| 包内内容 | Windows 四个程序、Linux/macOS 三个程序，以及各平台的 `help_index.html`、`docs/book/index.html` 完整 |
| 接口运行 | CLI 与 MCP 冒烟检查通过，不连接真实硬件 |
| Windows 安装包 | NSIS 安装和卸载通过，用户额外文件保留；IExpress 单独记录安装和手动移除结果 |
| Linux 安装包 | DEB 声明运行时依赖，安装、接口运行和卸载通过 |
| macOS 归档 | 三个程序双架构检查通过，并在 runner 本机架构运行接口冒烟检查 |

---

## 5. GitHub Release 配置

### 5.1 Tag 格式
```
v{MAJOR}.{MINOR}.{PATCH}
```
示例为 `v0.3.1`。

### 5.2 版本与提交校验

`verify-tag` 检查版本与根目录 `Cargo.toml` 中的 `workspace.package.version` 一致，允许预发布后缀。预演检出触发时的提交，正式发布检出 `refs/tags/{TAG}`。两种模式均要求该提交可从 `origin/develop` 到达，后续任务使用校验通过的提交 SHA。

```bash
git merge-base --is-ancestor HEAD origin/develop
```

### 5.3 Release Notes

- 发布说明保存为 `release_notes/RELEASE_NOTES_{TAG}.md`。
- 正文包含 Highlights、Fixes 和 Verification，按第 4.1 节的命令校验。

---

## 6. 预演与发布 / Release Flow

先更新工作区版本、锁文件与发布说明，执行 `.\scripts\task.ps1 preflight`（Windows）或 `./scripts/ubuntu/task.sh preflight`（Linux）。按实测结果填写发布说明，提交并推送到 `develop` 后开始预演。

```powershell
gh workflow run release.yml --ref develop -f tag_name=v0.3.1 -f rehearsal=true
```

预演可在创建标签前运行。验收时核对提交 SHA、离线帮助、三个平台的构建与产物检查，以及 `verify-artifacts` 的四项工件及校验和，并确认 `publish-release` 和 `publish-draft-on-failure` 均已跳过。预演不创建标签、正式 Release 或失败草稿。

正式发布时，给已验收的提交创建版本标签并单独推送该标签。手动重跑正式发布时指定已有标签，`rehearsal` 默认为 `false`。

---

## 7. 工件验收清单 / Artifact Verification Checklist

### Windows
- [ ] `robot_control_suite_{VERSION}_windows_x64-setup.exe` 存在
- [ ] `robot_control_suite_{VERSION}_windows_x64_portable.zip` 存在

### Linux
- [ ] `robot_control_suite_{VERSION}_amd64.deb` 存在

### macOS

- [ ] `robot_control_suite_{VERSION}_macos_universal.tar.gz` 存在，三个程序均包含 arm64 和 x86_64 架构

### 校验
- [ ] `checksums-sha256.txt` 存在
- [ ] 所有工件的 SHA256 校验和已记录

### Release
- [ ] GitHub Release 已创建
- [ ] Release Notes 已正确显示
- [ ] 所有工件已上传

---

## 8. 历史版本参考

| 版本 | Tag | Release Notes |
|------|-----|---------------|
| v0.2.3 | v0.2.3 | [RELEASE_NOTES_v0.2.3.md](../release_notes/RELEASE_NOTES_v0.2.3.md) |
| v0.2.2 | v0.2.2 | [RELEASE_NOTES_v0.2.2.md](../release_notes/RELEASE_NOTES_v0.2.2.md) |
| v0.2.1 | v0.2.1 | [RELEASE_NOTES_v0.2.1.md](../release_notes/RELEASE_NOTES_v0.2.1.md) |
| v0.2.0 | v0.2.0 | [RELEASE_NOTES_v0.2.0.md](../release_notes/RELEASE_NOTES_v0.2.0.md) |
| v0.1.9 | v0.1.9 | [RELEASE_NOTES_v0.1.9.md](../release_notes/RELEASE_NOTES_v0.1.9.md) |
| v0.1.8 | v0.1.8 | [RELEASE_NOTES_v0.1.8.md](../release_notes/RELEASE_NOTES_v0.1.8.md) |
| v0.1.7 | v0.1.7 | [RELEASE_NOTES_v0.1.7.md](../release_notes/RELEASE_NOTES_v0.1.7.md) |
| v0.1.1 | v0.1.1 | [RELEASE_NOTES_v0.1.1.md](../release_notes/RELEASE_NOTES_v0.1.1.md) |
| v0.1.0 | v0.1.0 | [RELEASE_NOTES_v0.1.0.md](../release_notes/RELEASE_NOTES_v0.1.0.md) |

> 最新版本及各版本详细变更内容请参阅 [`release_notes/RELEASE_INDEX.md`](../release_notes/RELEASE_INDEX.md)。

---

*本文档由 Robot Control Suite 团队维护，最后更新于 2027-01-01。*
