# 共享任务看板

## 当前基线

- 分支：`develop`；提交历史以 `git log` 为准。
- 已验证：`cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（2280 passed）。
- 规则：任务由 DeepSeek 代理执行/探查；主代理负责拆分、审查、集成和最终一次全量验证。未经检查不得提交。

## 进行中

| 任务 | 执行者 | 范围 | 当前状态 |
|---|---|---|---|
| 共享看板维护 | 主代理 | 本文件 | 每个任务保留验收证据和阻塞原因 |
| UI 验证矩阵收尾 | UIMatrix | 原生 GUI / 聚焦回归测试 | 已完成：Optimized(3) 跳过标签页过渡，`Style::animation_time = 0` 同步到 egui，状态色动画直接返回目标色；高对比度四种组合与双语标签有回归测试；全量验证通过 |

## 待办

| 任务 | 优先级 | 阻塞/说明 |
|---|---|---|
| 真实串口/Modbus/TCP 断线重连验证 | 高 | 需要真实设备或外部可控对端；回环测试已完成，不冒充硬件验证 |
| 发布 preflight 与安装包校验 | 高 | 本机缺少 PowerShell/Go；需在 CI 或具备工具链的机器执行 |
| MCP 与 GUI 实时状态桥接 | 中 | 当前是独立 stdio 进程；只有明确需要实时联动时才设计 IPC |
| 物理 CAN 后端 | 中 | 产品决策；当前明确为软件模拟，不添加伪后端 |
| 后台任务/连接编排继续拆分 | 低 | 偏好模型已去重；下一步先评估调用边界，避免只移动代码 |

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

## 变更记录

- 2026-11-30：建立看板；启动偏好模型去重和 TCP/UDP 回环测试。
- 2026-11-30：偏好模型与回环测试完成；全量验证 2275 passed；记录 UI 矩阵剩余项。
- 2026-12-01：UI 矩阵完成：高对比度四种 dark/light × contrast 组合通过；Optimized(3) 清除/不创建标签页过渡，66ms 重绘档位保持不变，`Style::animation_time = 0` 同步到 egui，状态色 reduced-motion 直接返回目标色；中英文四档动效标签通过。主代理修正 egui 0.31 不支持 `Options::reduce_motion` 的实现后，`cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`（2280 passed）及 no-jwt check 全部通过。真实串口/Modbus/TCP 断线重连仍为硬件/外部对端专属待办。
