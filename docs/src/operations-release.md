# 发布操作手册

## 目标
 
确保每次发布均通过同一条受控路径：版本推进、Tag、CI/CD 构建、资产校验。

## 前置条件

1. 当前分支为 develop。
2. 本地工作区干净。
3. 本地质量门禁通过：

```powershell
.\scripts\task.ps1 workflow-seal
.\scripts\task.ps1 check
```

4. 发布状态一致性审计通过（tag/发布说明/归档）：

```powershell
.\scripts\task.ps1 release-sync
```

## 提交与预演

1. 更新根目录 `Cargo.toml` 的工作区版本、`Cargo.lock` 和对应的发布说明。运行预检和本地发布包启动检查，按结果勾选 `Verification` 中的项目。以下命令使用 `v0.3.1` 作为示例。

```powershell
.\scripts\task.ps1 preflight
.\scripts\task.ps1 release-notes-validate -ReleaseNotesFile .\release_notes\RELEASE_NOTES_v0.3.1.md -ReleaseNotesMode release
```

2. 在 `develop` 提交已验证的改动，推送分支并手动启动预演。该操作以触发时的提交为准，允许版本标签尚未创建。

```powershell
git push --no-follow-tags origin develop
gh workflow run release.yml --ref develop -f tag_name=v0.3.1 -f rehearsal=true
```

3. 在 Actions 核对候选提交 SHA。确认质量门禁、离线帮助构建、三个平台的构建与包内冒烟检查，以及 `Verify release notes and artifacts` 均成功，`Publish Release` 和 `Publish Draft On Failure` 均为跳过。下载四个包和校验清单后，在同一目录运行 `sha256sum --check checksums-sha256.txt`。预演只保存 Actions 产物，不创建标签、正式 Release 或失败草稿。

## 正式发布

给已验收的提交创建版本标签并单独推送该标签，触发 Release 工作流。手动重跑正式发布时请指定已有标签，`rehearsal` 的默认值为 `false`。发布后对照 `release_notes/RELEASE_NOTES_vX.Y.Z.md` 核验远端正文。

## 目录约定

1. 发布说明统一维护在 `release_notes/RELEASE_NOTES_vX.Y.Z.md`。
2. 发布索引统一维护在 `release_notes/RELEASE_INDEX.md`（记录版本、Tag、本地/远端 Tag 状态、本地归档状态）。
3. 历史已发布二进制资产归档在 `release_notes/archive_assets/vX.Y.Z/`。
4. 根目录 `release_artifacts/` 与 `smoke_logs/` 属于发布流程临时产物目录，不入库。

## 索引维护

标准升版脚本会自动更新发布索引；也可手动重建：

```powershell
.\scripts\task.ps1 release-index
```

如需批量清理无效本地迭代残留并归一化：

```powershell
.\scripts\task.ps1 release-sync-apply
```

每次发布前后建议执行一次过程文件清理与目录守卫：

```powershell
.\scripts\task.ps1 workflow-seal
```

治理策略来源：`scripts/workspace-governance.json`，用于统一约束目录结构与过程文件路径。

## 手动发布（可选）

手动发布前，确保 `GITHUB_TOKEN` 可用于目标仓库，将四个包与经过核验的完整校验清单放在根目录下的 `release_artifacts/`。默认上传工具兼容历史版本，发现同版本的便携 ZIP 和 macOS 包时才会附加它们。发布 `0.3.1` 时，请先核对四个包的文件名和校验值。

```powershell
.\scripts\task.ps1 release-publish -ReleaseTag vX.Y.Z
```

如需覆盖路径，可用 `-ReleaseBodyFile` 指定正文，并用 `-ReleaseAsset` 传入包含四个包与校验清单的路径数组。

## 质量门禁说明

Release 工作流会在发布前执行：

1. 校验标签格式、工作区版本和提交在 `origin/develop` 上的可达性。
2. fmt、clippy、test、doc 全量检查。
3. 生成离线帮助，构建包含两个桌面应用、CLI 与独立 MCP 入口的 Windows、Linux 和 macOS 包。Windows 将工具 CLI 单独打包为 `rust_tools_suite_cli.exe`，保留 GUI 入口；Linux/macOS 的工具套件共用 GUI 与 CLI 程序。通过 `lipo` 确认三个 macOS 程序均包含 arm64 和 x86_64。
4. 校验发布说明的标题、正文及必备检查项，严格模式要求勾选 preflight，其他检查按实际完成情况记录。
5. 检查包内程序与帮助内容，执行不接硬件的 CLI 和 MCP 冒烟检查。在干净 runner 上验证 Windows NSIS 和 Linux DEB 的安装与卸载；macOS 在 Apple silicon 与 Intel runner 上分别运行同一通用归档的 CLI 和 MCP 冒烟检查。
6. 确认四个发布包均非空，生成并验证统一的 SHA-256 清单。

## 发布后验收

1. 校验 Release 页面包含 Windows 安装包、Windows 便携 ZIP、Linux DEB、macOS 通用压缩包和 `checksums-sha256.txt`。
2. 核对清单中 `.exe`、`.zip`、`.deb` 和 `.tar.gz` 四个文件的 SHA-256。
3. 记录发布链接和版本号到变更日志。
