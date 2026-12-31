# Rust Tools Suite

`rust_tools_suite` 是当前工作区唯一保留的聚合式桌面工具目录，统一提供 11 款高频工具、响应式布局、文件导入导出、双语与闭环流程面板。

> 默认启用 `gui`、`jwt` 和 `gpui`，提供 11 款工具。使用 `--no-default-features --features gui` 可构建含 10 款工具的经典界面，省去 JWT 解析工坊。

## 当前能力

- 11 款工具统一切换
- 双系统支持 (Windows 10+ & Ubuntu 20.04+)：原生 Windows 文件读写锁防呆机制，无阻塞重试，消除 UI 冻结
- 顶部菜单：`File / Edit / View / Tools / Help / Language`
- 宽屏侧栏 + 窄屏流程抽屉
- 文件导入、另存为结果、剪贴板复制
- 深色 / 浅色主题与 UI 缩放
- CJK 字体 fallback
- JWT Header/Payload 解析与可选 HS256 / RS256 验签

## 工具清单

1. 校验和工坊
2. JSON 工坊
3. 日志巡检
4. URL 编解码
5. 时间戳转换
6. Base64 工坊
7. UUID 批量生成
8. CSV 清洗工坊
9. JWT 解析工坊
10. Regex 巡检工坊
11. AT32 Bootloader 入口

## 目录结构

```text
rust_tools_suite/
├── Cargo.toml
├── build.rs
├── README.md
├── ARCHITECTURE_AND_USAGE.md
├── packaging/
│   ├── package_deb.sh
│   └── linux/
├── src/
│   ├── app.rs
│   ├── file_ops.rs
│   ├── guide.rs
│   ├── i18n.rs
│   ├── icons.rs
│   ├── settings.rs
│   ├── theme.rs
│   ├── workflow.rs
│   └── tools/
```

## 运行

Windows 默认打开 GPUI 工作台。校验和、JSON、日志、URL、时间戳、Base64、CSV 和正则工具可用 `Ctrl+V` 粘贴文本或 `Ctrl+O` 打开文件。UUID 工具可粘贴 1 到 1000 的生成数量。按 `Ctrl+Enter` 运行首个操作，按 `Ctrl+C` 复制结果。

选择“完整编辑器”可继续编辑当前工具的输入和结果。JWT 检查和 AT32 Bootloader 操作在完整编辑器中进行。其他平台和关闭 `gpui` 的桌面构建直接打开完整编辑器。

```bash
cargo run -p rust_tools_suite

# 在 Windows 默认构建中直接打开完整编辑器
cargo run -p rust_tools_suite -- --classic
```

## 测试

```bash
cargo fmt --check --manifest-path rust_tools_suite/Cargo.toml
cargo clippy --manifest-path rust_tools_suite/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path rust_tools_suite/Cargo.toml
```

## 相关文档

- 架构说明：[`ARCHITECTURE_AND_USAGE.md`](ARCHITECTURE_AND_USAGE.md)
- 工作区总览：[`../README.md`](../README.md)
- 发布手册：[`../docs/src/operations-release.md`](../docs/src/operations-release.md)
