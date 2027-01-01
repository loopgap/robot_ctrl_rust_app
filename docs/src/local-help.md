# 本地帮助页说明

`docs/help/index.html` 的职责很窄，但它不是无效文件。

## 它负责什么

- 在 `robot_control_rust` 和 `rust_tools_suite` 的完整编辑器中，点击“文档 / Documentation”会优先打开本地帮助页。
- Windows 便携 ZIP、NSIS 与 IExpress 安装包默认提供 `help_index.html` 和 `docs/`。macOS 归档将帮助放在程序同级；Linux DEB 将帮助安装到 `/usr/share/rust-tools-suite/`。完整手册的首页为 `docs/book/index.html`。
- GitHub 预演和发布先生成同一份离线帮助，再分发到三个平台的发布包。Windows 本地打包可用 `--docs-root` 复用已有帮助目录；显式使用 `--skip-docs` 时才省略帮助，这两个参数不能同时使用。

## 它不负责什么

- 它不是 `mdBook` 站点首页。
- 它不会替代 `docs/src` 下的章节内容。
- 它不会自动改写仓库根目录 `README.md`。

## 当前三套入口的关系

1. `docs/help/index.html`
   面向桌面程序的本地 HTML 帮助入口，适合浏览器直接打开。
2. `docs/src/*.md`
   面向 `mdBook` 的章节化手册，适合在线阅读、搜索和维护长文档。
3. `README.md`
   面向仓库首页的总览说明，负责工作区介绍和快速导航。

## 什么时候应该改它

- 需要补充“帮助菜单打开后第一屏看到什么”时，改这份 HTML。
- 需要补充安装、工作流、功能细节时，优先改 `docs/src` 里的 mdBook 章节。
- 需要改仓库首页展示时，改根目录 `README.md`。

## 当前程序中的实际查找位置

程序会优先尝试以下位置：

- 可执行文件同级的 `help_index.html`
- 可执行文件同级的 `help/index.html`
- 可执行文件同级的 `docs/index.html`
- 上级目录和工作目录中的帮助页与手册，包括仓库的 `docs/help/index.html`。Linux 还会检查 `/usr/share/rust-tools-suite/` 和 `/usr/share/doc/rust-tools-suite/`。

如果这些都不存在，程序才会回退到 GitHub 上的文档链接。



