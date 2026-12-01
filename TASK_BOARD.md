# 共享任务看板

## 当前基线

- 分支：`develop`；提交历史以 `git log` 为准。
- 已验证：`go run . preflight`（fmt、clippy、2280 项 debug/release 测试、release build、rustdoc）、11 个 CI feature 组合、`actionlint`、`cargo audit`、`cargo deny check`。
- 本地打包：IExpress 安装器与便携 ZIP 已生成，SHA-256 校验通过；未执行安装、未发布。
- 规则：任务由 DeepSeek 代理执行/探查；主代理负责拆分、审查、集成和最终一次全量验证。未经检查不得提交。

## 进行中

| 任务 | 执行者 | 范围 | 当前状态 |
|---|---|---|---|
| 共享看板维护 | 主代理 | 本文件 | 每个任务保留验收证据和阻塞原因 |

## 待办

| 任务 | 优先级 | 阻塞/说明 |
|---|---|---|
| 真实串口/Modbus/TCP 断线重连验证 | 高 | 需要真实设备或外部可控对端；回环测试已完成，不冒充硬件验证 |
| MCP 与 GUI 实时状态桥接 | 中 | 当前是独立 stdio 进程；只有明确需要实时联动时才设计 IPC |
| 物理 CAN 后端 | 中 | 产品决策；当前明确为软件模拟，不添加伪后端 |
| 后台任务/连接编排继续拆分 | 低 | 偏好模型已去重；下一步先评估调用边界，避免只移动代码 |
| `chrono` 兼容迁移评估 | 低 | 当前仅 unmaintained advisory；迁移需保持 `DateTime<Local>` 的 serde 兼容性 |

## 已完成

| 任务 | 证据 |
|---|---|
| 原始字节日志、报文边界、重连、Modbus、E-stop 修复 | `6e99b62`、`2c5f531` |
| 文档与 MCP/CAN/USB 边界一致 | `dc8e6a2` |
| 导航与 UI 状态结构优化 | `82f2766` |
| 操作员交互与工具键盘导航 | `93bd731` |
| 偏好模型去重 | `UiState` serde flatten 保持 60 个原有平铺 JSON key；48 个瞬态字段不落盘；LLM key 和输入状态保留；旧配置/250% 缩放/钳位有回归测试 |
| TCP/UDP 回环集成测试 | 新增 4 个本地回环测试；服务模块 TCP 33 + UDP 24 通过；新测试重复 10 次无失败 |
| 快捷键冲突修复 | Shift+Ctrl+L 先于 Ctrl+L 消费；新增测试确认切换语言且日志不清空 |
| UI 验证矩阵收尾 | `3e10d47`；高对比度、双语标签和 reduced-motion 回归测试通过 |
| 本地 CI/CD 与安全门禁 | preflight、11 个 feature 组合、actionlint、Go 测试、audit/deny 全通过；安装器与便携 ZIP 的 SHA-256 校验通过 |
| v0.2.3 正式发布 | Release run `46618367026` 全通过；4 个发布资产已下载并通过 SHA-256 复验；Release 非 draft/prerelease |
| 依赖安全修复 | 定向升级 cookie/rustls/rustls-webpki/url/webpki-roots/tokio 及两个 yanked 包；stdio-only rmcp 与 chrono 例外均有书面边界 |

## 变更记录

- 2026-11-30：建立看板；启动偏好模型去重和 TCP/UDP 回环测试。
- 2026-11-30：偏好模型与回环测试完成；全量验证 2275 passed；记录 UI 矩阵剩余项。
- 2026-12-01：`v0.2.3` 已指向 `d33ee46c72` 并推送；Release run `46618367026` 的 tag 校验、质量门禁、Windows/Linux/macOS 构建和发布全部成功。5 个 Release 文件已下载，4 个资产的 SHA-256 均通过；发布说明与索引回填最终证据。
- 2026-12-01：本地完整交付门禁完成：登记 `TASK_BOARD.md` 以通过 workspace guard；定向升级 8 项有修复版本的漏洞依赖及 Tokio unsound，并清除两个 yanked 包；stdio-only rmcp advisory 例外有明确边界。`cargo audit` 0 漏洞、`cargo deny check` 通过。`go run . preflight`、11 个 CI feature 组合、actionlint、Go 测试、Windows 安装器/便携 ZIP 及 SHA-256 校验通过。`release-sync --strict` 仅报告既有 `v0.2.3` 为本地 stage tag；不推 tag、不发布 Release。
- 2026-12-01：UI 矩阵完成：高对比度四种 dark/light × contrast 组合通过；Optimized(3) 清除/不创建标签页过渡，66ms 重绘档位保持不变，`Style::animation_time = 0` 同步到 egui，状态色 reduced-motion 直接返回目标色；中英文四档动效标签通过。主代理修正 egui 0.31 不支持 `Options::reduce_motion` 的实现后，`cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（2280 passed）及 no-jwt check 全部通过。真实串口/Modbus/TCP 断线重连仍为硬件/外部对端专属待办。
