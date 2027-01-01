# Rust Serial 工作区智能手册

> 极致性能 · 高度智能化 · 统一工作区

[![CI](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/ci.yml/badge.svg)](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/ci.yml)
[![Security Audit](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/audit.yml/badge.svg)](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/audit.yml)
[![Release](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/release.yml/badge.svg)](https://github.com/loopgap/robot_ctrl_rust_app/actions/workflows/release.yml)

## 项目简介

Rust Serial 工作区是一个统一的、**极致性能与高度智能化**的 Rust 串行设备工作区，包含：

- **机器人控制主应用** (`robot_control_rust`) - 工业控制、协议调试、可视化与联调能力
- **桌面工具套件** (`rust_tools_suite`) - 统一 GUI 聚合入口（含 11 款高频工具）

## 核心特性

### 🚀 极致性能 UI

Windows 默认打开 GPUI 工作台，可进入基于 `egui` 的完整编辑器；Linux、macOS 及未启用 `gpui` 特性的构建直接打开完整编辑器。

### 🔧 多协议支持

| 协议类型 | 支持明细 |
|---------|---------|
| 串行通信 | Serial (RS232/RS485/RS422) |
| 网络协议 | TCP / UDP |
| CAN 总线 | 软件模拟器 / 帧记录器（无硬件后端），支持 CAN 2.0 / CAN FD 帧模型 |
| 工业协议 | Modbus RTU / Modbus TCP |
| USB | 仅 CDC ACM（通过串口别名接入） |

### 🧠 智能控制算法

- **经典控制**: PID、增量 PID、Bang-Bang、串级 PID
- **高级控制**: Smith 预测器、ADRC、LADRC、LQR、MPC
- **智能调参**: 模糊 PID、神经网络建议、外部 LLM API 建议

### 🔄 智能 Git 工作流

- `rusktask smart-bump` 支持 Semantic Versioning 自动升号与全量生成 Changelog
- 根目录脚本统一执行检查、发布审计与工作区守卫
- 本地 Git Hooks 拦截性能退化

### 🌐 高效协议解包

协议解析以纯 Rust 标准库实现，采用分帧与增量缓冲降低拷贝开销，无第三方解析器或跨线程框架绑定。

### 🔌 纯 Rust 协议核心

控制引擎的协议解析以纯 Rust 实现，无外部 C 依赖，无需导出动态库或 FFI 桥接。

## 目录结构

```
rust_serial/
├── robot_control_rust/     # 机器人控制主应用
│   ├── src/
│   │   ├── models/         # 协议模型、算法模型
│   │   ├── services/       # 串口/TCP/UDP/CAN/LLM/MCP 服务
│   │   └── views/          # UI 页面组件
│   └── scripts/            # 打包与预检脚本
├── rust_tools_suite/       # 桌面工具套件 (统一 GUI 聚合入口)
│   └── src/tools/          # 11 款工具实现
├── docs/                   # mdBook 文档
└── scripts/                # 开发脚本与 Git Hooks
```

## 快速导航

- [快速入门](getting-started.md) - 环境准备与首次运行
- [本地帮助页说明](local-help.md) - 解释 `docs/help/index.html`、程序帮助菜单和 mdBook 的关系
- [机器人主控](robot-control/index.html) - 主应用完整功能指南
- [工具套件](micro-tools/index.html) - `rust_tools_suite` 使用手册
- [工具套件架构](tools-suite-architecture.md) - 聚合目录结构与设计说明
- [开发与工作流](workflow.md) - Git 工作流与自动化
- [智能排障](troubleshooting.md) - 常见问题与解决方案

## 智能化开发工作流

### CI/CD 流水线

| 工作流 | 触发条件 | 核心能力 |
|--------|----------|----------|
| **CI** | PR / push 到 main/develop | 格式检查、Clippy、测试、文档阻断 |
| **Security Audit** | 每周一 / 依赖变更 | cargo-audit 与 cargo-deny 门禁 |
| **Release** | push tag v* / 手动运行 | 构建 Windows 安装包和便携 ZIP、Linux DEB、macOS 双架构归档及 SHA256 清单；预演模式仅构建校验，正式发布同步本地 release notes 正文 |

## 本地开发

```powershell
# 格式检查
cargo fmt --check

# Clippy 分析
cargo clippy --all-targets

# 运行测试
cargo test

# 一键预检 (Windows)
.\scripts\task.ps1 preflight
```

## 失败处理规范

所有阻断型检查都会输出标准化的错误报告：

- **问题摘要** - 简短描述当前错误
- **建议命令** - Auto-fix 执行指令
- **修改方向** - 修复思路指引
- **排查位置** - 下一步排查建议
- **文档链接** - 直通 mdBook 智能排查文档

## 许可证

本项目采用 GPL-3.0-only 许可证。详见 [LICENSE](https://github.com/loopgap/robot_ctrl_rust_app/blob/develop/LICENSE) 文件。
