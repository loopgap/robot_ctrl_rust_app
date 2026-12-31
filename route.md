# 项目开发路线与规范 (Route.md)

> **最高原则**：统一覆盖、严格阻断、智能修复、极致性能。任何代码合并必须通过全量自动化验证。

---

## 1. 目录架构与分类规范

本工作区采用多项目协作模式，新增功能必须按类别归集：

- **`robot_control_rust/`**：核心控制引擎与高性能工业级 GUI。
  - 逻辑：`src/models/` (无 UI 逻辑), `src/services/` (通讯层)。
  - `src/views/` 存放专业界面的 egui 视图。
- **`crates/desktop_ui/`** 提供两款应用共享的 GPUI 窗口与组件。
- **`rust_tools_suite/`**：聚合式 GUI 工具套件，提供统一入口（含 CSV/JWT/Regex 等高频工具）。
- **`docs/`**：基于 `mdBook` 的全局手册，记录用户指南与排障手册。
- **`scripts/`**：全工作区共享的自动化脚本系统。

---

## 2. 拓展与添加功能流程 (Standardized Workflow)

每个新功能或重大修改必须遵循以下生命周期：

### 2.1 调研与策略 (Research & Strategy)
- 检查 `robot_control_rust/ARCHITECTURE_AND_USAGE.md`，确保新功能符合现有架构模式。
- **性能约束**　优先考虑异步 (`tokio`) 与零拷贝解析 (`nom`)。桌面界面使用硬件加速渲染。

### 2.2 实现与测试 (Implementation & Testing)
- **代码规范**：必须通过 `cargo fmt` 和 `cargo clippy`（严格模式）。
- **测试覆盖**：每个 `model` 或 `service` 必须包含单元测试。
- **国际化**：所有 UI 字符串必须集成到 `i18n.rs`，支持中英双语。

### 2.3 文档关联更新 (Documentation)
- **同步更新**：修改代码后，必须更新对应的子项目 `README.md`。
- **架构记录**：若涉及核心架构变更，必须更新 `robot_control_rust/ARCHITECTURE_AND_USAGE.md`。
- **手册同步**：如果是用户可见功能，需在 `docs/src/` 中增加相应章节。

---

## 3. 验证与自动化守则 (Validation Gate)

在提交任何更改前，开发者必须在本地运行以下验证：

```powershell
# 1. 固化工作区状态（过程文件清理 + 结构守卫 + 发布状态审计）
.\scripts\task.ps1 workflow-seal

# 2. 快速检查
.\scripts\task.ps1 check

# 3. 推送前全量审查 (包含安全审计与跨项目测试)
cd .\scripts\go\rusktask; go run . review --before-push
```

**严禁**跳过 `Git Hooks`。如果验证失败，必须根据“失败建议格式”进行智能修复后再提交。

目录与过程文件治理规则统一固化在 `scripts/workspace-governance.json`，禁止在脚本中分散硬编码路径策略。

---

## 4. 框架与标准指定

- **UI 框架**　Windows 默认启用 `gpui` 工作台。专业界面使用 `egui` / `eframe`，支持 `--classic` 直接启动，并作为其他平台和关闭 `gpui` 时的桌面入口。禁止引入 WebView 或重型容器。
- **通讯标准**：基于串口、TCP、UDP、CAN 的通讯必须抽象为 `DataChannel` 模型。
- **提交规范**：遵循 `Conventional Commits` (feat, fix, docs, refactor, perf, test)。

---

## 4.1 构建规范 (Build Profiles)

本工作区采用 **互斥构建策略**，同一时间仅保留一种构建产物以节省磁盘空间。

### 4.1.1 构建命令

| 场景 | 命令 | 产物位置 |
|------|------|----------|
| **开发构建** | `cargo clean && cargo build` | `target/debug/` |
| **发布构建** | `cargo clean && cargo build --release` | `target/release/` |
| **验证 debug** | `cargo run` | - |
| **验证 release** | `cargo run --release` | - |

### 4.1.2 Profile 配置

根目录 `Cargo.toml` 中定义 workspace 级优化参数：

```toml
[profile.dev]
opt-level = 1
debug = 0
strip = true
codegen-units = 16
panic = "abort"
incremental = false

[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
strip = true
panic = "abort"
incremental = false
```

### 4.1.3 清理规则

| 构建类型 | 何时清理 | 目的 |
|----------|----------|------|
| `target/debug/` | 切换到 release 构建前 | 释放空间，避免产物混淆 |
| `target/release/` | 切换到 debug 构建前 | 释放空间，避免产物混淆 |
| `target/` 全局 | 大版本升级或依赖变更后 | 确保完全重编译 |

### 4.1.4 构建检查清单

- [ ] 开发构建前确认 `target/release/` 产物已无用
- [ ] 发布构建前确认 `target/debug/` 产物已无用
- [ ] 构建完成后运行 `.\scripts\task.ps1 check` 验证
- [ ] 勿将 `target/` 目录提交至 Git

---

## 5. 持续改进

本项目鼓励“文档即代码”。如果发现 `route.md` 或自动化脚本有不完善之处，应优先发起针对规范本身的优化 PR。

---

## 6. 发布治理规范 (Tag & Release Governance)

- **Tag 规范**：仅允许在 `main/master` 产生 `vMAJOR.MINOR.PATCH`（可扩展 `-rc.N` 预发布后缀）。
- **本地前置**：打 tag 前必须通过 `.\scripts\task.ps1 preflight`。
- **发布入口**：使用 `.\scripts\task.ps1 smart-bump` 完成升号、annotated tag 和发布说明草稿。
- **Release 必需资产**：
  - `robot_control_rust.exe`
  - `rust_tools_suite.exe`
  - `RobotControlSuite_Setup.exe`
  - `checksums-sha256.txt`
- **Release 正文来源**：远端 Release 正文必须与本地 `release_notes/RELEASE_NOTES_vX.Y.Z.md` 保持一致。
- **质量门禁**：Release 流水线必须包含 tag 策略校验、Windows 可执行文件 smoke test、哈希清单生成。
- **回滚机制**：发布失败时优先使用 `.\scripts\task.ps1 smart-rollback` 进行 tag/release/版本提交回滚。
