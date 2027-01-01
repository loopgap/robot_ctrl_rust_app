# 快速入门

## 克隆与构建

```powershell
git clone https://github.com/loopgap/robot_ctrl_rust_app.git rust_serial
cd rust_serial
cargo build --release --manifest-path robot_control_rust/Cargo.toml
cargo build --release --manifest-path rust_tools_suite/Cargo.toml
```

## 运行两个正式产品

```powershell
# 机器人控制主应用
cargo run --release --manifest-path robot_control_rust/Cargo.toml

# 工具套件
cargo run --release --manifest-path rust_tools_suite/Cargo.toml
```

在完整编辑器中点击“文档 / Documentation”，程序先查找可执行文件同级的 `help_index.html`、`help/index.html`、`docs/index.html`，再查找上级目录和工作目录中的本地帮助与手册；都不存在时回退到 GitHub 文档。完整查找位置见[本地帮助页说明](local-help.md)。

## 本地验证

```powershell
.\scripts\task.ps1 workflow-seal
.\scripts\task.ps1 check
cargo test --manifest-path robot_control_rust/Cargo.toml
cargo test --manifest-path rust_tools_suite/Cargo.toml
```

## 推荐阅读

- [机器人主控](robot-control/index.html)
- [工具套件](micro-tools/index.html)
- [本地帮助页说明](local-help.md)
- [工具套件架构](tools-suite-architecture.md)
- [发布操作手册](operations-release.md)
